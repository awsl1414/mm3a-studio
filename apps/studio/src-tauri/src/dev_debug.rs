//! 仅在 `dev-debug` feature 下编译的开发态结构化诊断、有界环形追踪与可控测试钩子模块。
//!
//! 关键安全边界：
//! - 严禁 `unsafe`、`unwrap()`、`expect()`、`panic!`；所有互斥锁均通过 `PoisonError::into_inner` 恢复；
//! - 严禁在生产默认构建下注册任何 `dev_*` 命令或编入 `InMemoryMockTransport`；
//! - 严禁绕过任何 MM3A 硬件安全红线（ADR-002 / E-07 / E-10 / E-11 / E-15 / ACM8625S 分频护栏）；
//! - 所有追踪记录统一递归脱敏，绝不输出明文密码、验证码或 Token。

// Tauri 2 的 #[tauri::command] 要求 AppHandle 与 State<'_, T> 按值传入以实现 CommandArg。
#![allow(clippy::needless_pass_by_value)]

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use mm3a_ai::AiSecretStorageBackend;
use mm3a_core::{ControllerTiming, Mm3aController};
use mm3a_fot::inspect_fot;
use mm3a_fot::test_fixtures::build_default_synthetic_fot;
use mm3a_protocol::FirmwareTrack;
use mm3a_protocol::HidCommand;
use mm3a_protocol::constants::{
    FOT_BLOCKS, HID_OP_READ, HID_REPORT_ID, HID_REPORT_LEN, OTA_DATA_SEQ_START,
    OTA_MIN_POST_COMMIT_HOLD_MS, PEQ_BAND_COUNT_MAX,
};
use mm3a_storage::{MaintenanceReport, StorageEngine};
use mm3a_transport::{BleTransport, HidTransport, InMemoryMockTransport};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, State};

use crate::ai::AiRuntimeState;
use crate::commands;
use crate::error::CommandError;
use crate::prefs_store::MAX_PREFERENCES_JSON_BYTES;
use crate::state::{StorageMaintenanceState, StudioSnapshotDto, StudioState};

/// 有界环形追踪缓冲默认上限（500 条）。
pub const DEV_TRACE_CAPACITY: usize = 500;
/// `dev_get_trace` 返回的最近 Mock TX 十六进制帧摘要上限（HID / GAIA 各最多 50 条）。
pub const DEV_TRACE_MOCK_TX_LIMIT: usize = 50;
/// `dev_get_trace` 未显式指定 `limit` 时的默认返回条数。
pub const DEV_TRACE_DEFAULT_LIMIT: usize = 100;
/// `dev_build_synthetic_fot` 未显式指定文件名时的默认产出名。
pub const DEFAULT_SYNTHETIC_FOT_NAME: &str = "MM3A-synthetic-dev.fot";
/// 进程内 Mock 初始轨道环境变量。
pub const ENV_MOCK_TRACK: &str = "MM3A_MOCK_TRACK";

const REDACTED_PLACEHOLDER: &str = "[REDACTED]";
const SENSITIVE_KEY_TOKENS: [&str; 9] = [
    "password",
    "passwd",
    "secret",
    "token",
    "authcode",
    "verifycode",
    "emailcode",
    "authorization",
    "cookie",
];
const ALLOWED_MOCK_OTA_PHASES: [&str; 7] = [
    "idle",
    "handshaking",
    "streaming",
    "post_commit_hold",
    "completed",
    "failed",
    "preview_simulated",
];

static SYNTHETIC_FOT_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 解析 `MM3A_MOCK_TRACK` 环境变量值（大小写不敏感，兼容 `-` / `_` 分隔）。
pub fn parse_mock_track(raw: &str) -> Option<FirmwareTrack> {
    let normalized: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|ch| !matches!(ch, '-' | '_' | ' '))
        .collect();
    match normalized.as_str() {
        "stock125" | "stock" | "1.2.5" => Some(FirmwareTrack::Stock125),
        "v2lite" => Some(FirmwareTrack::V2Lite),
        "v2full" => Some(FirmwareTrack::V2Full),
        "v2debug" => Some(FirmwareTrack::V2Debug),
        _ => None,
    }
}

/// 从 `MM3A_MOCK_TRACK` 环境变量解析初始进程内 Mock 固件轨道。
pub fn resolve_env_mock_track() -> Option<FirmwareTrack> {
    std::env::var(ENV_MOCK_TRACK)
        .ok()
        .and_then(|raw| parse_mock_track(&raw))
}

fn current_timestamp_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    u64::try_from(millis).unwrap_or(u64::MAX)
}

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    if lower == "code" || lower == "otp" || lower == "pin" {
        return true;
    }
    SENSITIVE_KEY_TOKENS
        .iter()
        .any(|token| lower.contains(token))
}

/// 递归脱敏追踪 JSON 载荷，防止任何凭据字段（密码、验证码、Token）写入环形缓冲。
pub fn sanitize_trace_value(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut sanitized = Map::with_capacity(map.len());
            for (key, val) in map {
                if is_sensitive_key(&key) {
                    sanitized.insert(key, Value::String(REDACTED_PLACEHOLDER.to_owned()));
                } else {
                    sanitized.insert(key, sanitize_trace_value(val));
                }
            }
            Value::Object(sanitized)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sanitize_trace_value).collect()),
        other => other,
    }
}

/// 单条结构化开发追踪记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevTraceEntry {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub kind: String,
    pub name: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    pub detail: Value,
}

/// 有界环形追踪缓冲（默认上限 500 条，溢出时淘汰最旧记录）。
#[derive(Debug)]
pub struct DevTraceBuffer {
    capacity: usize,
    next_seq: u64,
    entries: VecDeque<DevTraceEntry>,
}

impl Default for DevTraceBuffer {
    fn default() -> Self {
        Self::with_capacity(DEV_TRACE_CAPACITY)
    }
}

impl DevTraceBuffer {
    pub fn with_capacity(capacity: usize) -> Self {
        let bounded = capacity.max(1);
        Self {
            capacity: bounded,
            next_seq: 1,
            entries: VecDeque::with_capacity(bounded),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        kind: impl Into<String>,
        name: impl Into<String>,
        ok: bool,
        duration_ms: Option<u64>,
        revision: Option<u64>,
        error_code: Option<String>,
        detail: Value,
    ) -> DevTraceEntry {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let entry = DevTraceEntry {
            seq,
            timestamp_ms: current_timestamp_ms(),
            kind: kind.into(),
            name: name.into(),
            ok,
            duration_ms,
            revision,
            error_code,
            detail: sanitize_trace_value(detail),
        };
        if self.entries.len() >= self.capacity {
            let _ = self.entries.pop_front();
        }
        self.entries.push_back(entry.clone());
        entry
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn clear(&mut self) -> usize {
        let cleared = self.entries.len();
        self.entries.clear();
        cleared
    }

    pub fn recent(&self, limit: Option<usize>, kind: Option<&str>) -> Vec<DevTraceEntry> {
        let max_items = limit.unwrap_or(DEV_TRACE_DEFAULT_LIMIT).min(self.capacity);
        let kind_filter = kind.map(str::trim).filter(|k| !k.is_empty());
        let mut collected: Vec<DevTraceEntry> = self
            .entries
            .iter()
            .rev()
            .filter(|entry| {
                kind_filter.is_none_or(|expected| entry.kind.eq_ignore_ascii_case(expected))
            })
            .take(max_items)
            .cloned()
            .collect();
        collected.reverse();
        collected
    }
}

/// 进程内 `InMemoryMockTransport` 与单拥有者 `Mm3aController` 绑定会话。
pub struct DevMockSession {
    pub track: FirmwareTrack,
    pub transport: Arc<InMemoryMockTransport>,
    pub controller: Arc<Mm3aController>,
    pub hid_tx_offset: usize,
    pub gaia_tx_offset: usize,
    pub ota_ack_offset: usize,
}

impl DevMockSession {
    pub fn with_transport_mode(
        track: FirmwareTrack,
        transport_mode: DevScenarioTransportMode,
        online: bool,
    ) -> Self {
        let transport = Arc::new(InMemoryMockTransport::new(track));
        let hid: Option<Arc<dyn HidTransport>> = if online
            && matches!(
                transport_mode,
                DevScenarioTransportMode::UsbHid | DevScenarioTransportMode::UsbAndBle
            ) {
            Some(Arc::clone(&transport) as Arc<dyn HidTransport>)
        } else {
            None
        };
        let ble: Option<Arc<dyn BleTransport>> = if online
            && matches!(
                transport_mode,
                DevScenarioTransportMode::BleGatt | DevScenarioTransportMode::UsbAndBle
            ) {
            Some(Arc::clone(&transport) as Arc<dyn BleTransport>)
        } else {
            None
        };
        let controller = Arc::new(Mm3aController::with_timing(
            hid,
            ble,
            ControllerTiming::fast_for_tests(),
        ));
        Self {
            track,
            transport,
            controller,
            hid_tx_offset: 0,
            gaia_tx_offset: 0,
            ota_ack_offset: 0,
        }
    }

    pub fn tx_counts(&self) -> DevMockTxCountsDto {
        let hid = self
            .transport
            .hid_tx_log()
            .len()
            .saturating_sub(self.hid_tx_offset);
        let gaia = self
            .transport
            .gaia_tx_log()
            .len()
            .saturating_sub(self.gaia_tx_offset);
        // `InMemoryMockTransport` 仅公开 `ota_blocks_acked()` 计数，此处同步映射为已确认 OTA 块增量。
        let ota = self
            .transport
            .ota_blocks_acked()
            .saturating_sub(self.ota_ack_offset);
        DevMockTxCountsDto { hid, gaia, ota }
    }

    pub fn tx_summary(&self) -> DevMockTxSummaryDto {
        let hid_log = self.transport.hid_tx_log();
        let hid_slice = hid_log.get(self.hid_tx_offset..).unwrap_or(&[]);
        let hid_start = hid_slice.len().saturating_sub(DEV_TRACE_MOCK_TX_LIMIT);
        let hid_recent_hex = hid_slice[hid_start..]
            .iter()
            .map(|frame| format_hex_frame(frame, true))
            .collect();

        let gaia_log = self.transport.gaia_tx_log();
        let gaia_slice = gaia_log.get(self.gaia_tx_offset..).unwrap_or(&[]);
        let gaia_start = gaia_slice.len().saturating_sub(DEV_TRACE_MOCK_TX_LIMIT);
        let gaia_recent_hex = gaia_slice[gaia_start..]
            .iter()
            .map(|frame| format_hex_frame(frame, false))
            .collect();

        let ota_blocks_acked = self
            .transport
            .ota_blocks_acked()
            .saturating_sub(self.ota_ack_offset);

        DevMockTxSummaryDto {
            hid_recent_hex,
            gaia_recent_hex,
            ota_blocks_acked,
        }
    }

    pub fn reset_tx_offsets(&mut self) {
        self.hid_tx_offset = self.transport.hid_tx_log().len();
        self.gaia_tx_offset = self.transport.gaia_tx_log().len();
        self.ota_ack_offset = self.transport.ota_blocks_acked();
    }
}

fn format_hex_frame(bytes: &[u8], trim_trailing_zeros: bool) -> String {
    let effective_len = if trim_trailing_zeros {
        let last_non_zero = bytes.iter().rposition(|&b| b != 0).map_or(0, |idx| idx + 1);
        last_non_zero.max(8).min(bytes.len())
    } else {
        bytes.len()
    };
    let mut out = String::with_capacity(effective_len.saturating_mul(3));
    for (idx, byte) in bytes[..effective_len].iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let _ = write!(&mut out, "{byte:02X}");
    }
    out
}

/// 挂载在 `StudioState` 上的开发态调试状态容器（仅 `#[cfg(feature = "dev-debug")]` 存在）。
#[derive(Default)]
pub struct DevDebugState {
    traces: Mutex<DevTraceBuffer>,
    mock_session: Mutex<Option<DevMockSession>>,
}

impl DevDebugState {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_trace(
        &self,
        kind: impl Into<String>,
        name: impl Into<String>,
        ok: bool,
        duration_ms: Option<u64>,
        revision: Option<u64>,
        error_code: Option<String>,
        detail: Value,
    ) {
        let mut guard = self.traces.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = guard.record(kind, name, ok, duration_ms, revision, error_code, detail);
    }

    pub fn trace_count(&self) -> usize {
        self.traces
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    pub fn get_trace(&self, limit: Option<usize>, kind: Option<&str>) -> DevTraceResponseDto {
        let (total_count, entries) = {
            let guard = self.traces.lock().unwrap_or_else(PoisonError::into_inner);
            (guard.len(), guard.recent(limit, kind))
        };
        let mock_tx = {
            let guard = self
                .mock_session
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            guard.as_ref().map(DevMockSession::tx_summary)
        };
        DevTraceResponseDto {
            total_count,
            entries,
            mock_tx,
        }
    }

    pub fn clear_trace(&self) -> DevClearTraceResultDto {
        let cleared_traces = {
            let mut guard = self.traces.lock().unwrap_or_else(PoisonError::into_inner);
            guard.clear()
        };
        let mock_tx_reset = {
            let mut guard = self
                .mock_session
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(session) = guard.as_mut() {
                session.reset_tx_offsets();
                true
            } else {
                false
            }
        };
        DevClearTraceResultDto {
            cleared_traces,
            mock_tx_reset,
        }
    }

    pub fn install_mock_track(&self, track: FirmwareTrack) -> Arc<Mm3aController> {
        self.install_mock_scenario(track, DevScenarioTransportMode::UsbAndBle, true)
    }

    pub fn install_mock_scenario(
        &self,
        track: FirmwareTrack,
        transport_mode: DevScenarioTransportMode,
        online: bool,
    ) -> Arc<Mm3aController> {
        let session = DevMockSession::with_transport_mode(track, transport_mode, online);
        let ctrl = Arc::clone(&session.controller);
        let mut guard = self
            .mock_session
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = Some(session);
        ctrl
    }

    pub fn is_mock_active(&self) -> bool {
        self.mock_session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    pub fn mock_track(&self) -> Option<FirmwareTrack> {
        self.mock_session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|s| s.track)
    }

    pub fn mock_controller(&self) -> Option<Arc<Mm3aController>> {
        self.mock_session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|s| Arc::clone(&s.controller))
    }

    pub fn mock_transport_and_controller(
        &self,
    ) -> Option<(
        FirmwareTrack,
        Arc<InMemoryMockTransport>,
        Arc<Mm3aController>,
    )> {
        self.mock_session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|s| (s.track, Arc::clone(&s.transport), Arc::clone(&s.controller)))
    }

    pub fn replace_mock_transport(&self, transport: Arc<InMemoryMockTransport>) {
        let mut guard = self
            .mock_session
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = guard.as_mut() {
            session.transport = transport;
            session.hid_tx_offset = 0;
            session.gaia_tx_offset = 0;
            session.ota_ack_offset = 0;
        }
    }

    pub fn mock_tx_counts(&self) -> Option<DevMockTxCountsDto> {
        self.mock_session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(DevMockSession::tx_counts)
    }
}

// ============================================================================
// Dev-Only IPC DTO 定义
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevWindowStateDto {
    pub label: String,
    pub visible: bool,
    pub focused: bool,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevMockTxCountsDto {
    pub hid: usize,
    pub gaia: usize,
    pub ota: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevDiagnosticsDumpDto {
    pub active_backend: String,
    pub mock_track: Option<FirmwareTrack>,
    pub snapshot: StudioSnapshotDto,
    pub preview_active: bool,
    pub allow_preview: bool,
    pub enable_native_discovery: bool,
    pub is_ota_active: bool,
    pub daemon_endpoint: Option<String>,
    pub controller_session_generation: Option<u64>,
    pub windows: Vec<DevWindowStateDto>,
    pub mock_tx_counts: Option<DevMockTxCountsDto>,
    pub trace_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevMockTxSummaryDto {
    pub hid_recent_hex: Vec<String>,
    pub gaia_recent_hex: Vec<String>,
    pub ota_blocks_acked: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevTraceResponseDto {
    pub total_count: usize,
    pub entries: Vec<DevTraceEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mock_tx: Option<DevMockTxSummaryDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevClearTraceResultDto {
    pub cleared_traces: usize,
    pub mock_tx_reset: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DevInjectMockFaultRequest {
    HidCollision {
        #[serde(default)]
        on_cmd: Option<u8>,
        #[serde(default)]
        actual_cmd: Option<u8>,
    },
    PeqBandWriteFail {
        band: u8,
    },
    OtaBlockError {
        block_index: u16,
        status: u8,
    },
    OtaWrongAckSeq {
        block_index: u16,
        #[serde(default)]
        wrong_seq: Option<u8>,
    },
    BleGaiaTimeout {
        enabled: bool,
    },
    NegotiatedMtu {
        mtu: u16,
    },
    PushStaleHidReport {
        #[serde(default)]
        cmd: Option<u8>,
        #[serde(default)]
        count: Option<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevInjectMockFaultResultDto {
    pub applied: bool,
    pub fault: String,
    pub detail: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevSyntheticFotDto {
    pub path: String,
    pub size_bytes: usize,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DevWindowControlRequest {
    Query,
    ShowPopover,
    HidePopover,
    ShowMascot,
    HideMascot,
    FocusMain,
    SetMockOtaPhase { phase: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevWindowControlResultDto {
    pub windows: Vec<DevWindowStateDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<StudioSnapshotDto>,
}

/// L2 SQLite 业务表脱敏行数摘要（物理上不含任何凭据或明文内容）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevL2TableCountsDto {
    pub peq_profiles: u64,
    pub custom_target_curves: u64,
    pub room_measurements: u64,
    pub community_favorites_cache: u64,
    pub ai_conversations: u64,
    pub ai_messages: u64,
    pub app_kv_state: u64,
    pub asset_blobs: u64,
}

/// `dev_inspect_storage_health` 返回的四层分级存储脱敏健康快照（永不返回明文 API Key / Token）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevStorageHealthDto {
    pub maintenance_report: MaintenanceReport,
    pub l1_preferences_bytes: u64,
    pub l1_budget_bytes: u64,
    pub l1_within_budget: bool,
    pub l2_db_bytes: u64,
    pub l2_table_counts: DevL2TableCountsDto,
    pub l3_blobs_bytes: u64,
    pub l3_cache_bytes: u64,
    pub secret_storage_backend: AiSecretStorageBackend,
    pub redacted: bool,
}

const fn default_scenario_transport_mode() -> DevScenarioTransportMode {
    DevScenarioTransportMode::UsbAndBle
}

const fn default_scenario_online() -> bool {
    true
}

/// `dev_apply_scenario` 支持的传输拓扑枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DevScenarioTransportMode {
    UsbHid,
    BleGatt,
    UsbAndBle,
}

/// `dev_apply_scenario` 请求载荷：一次性切换 Mock 固件轨道、传输模式与在线态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevApplyScenarioRequest {
    pub track: FirmwareTrack,
    #[serde(default = "default_scenario_transport_mode")]
    pub transport_mode: DevScenarioTransportMode,
    #[serde(default = "default_scenario_online")]
    pub online: bool,
}

/// `dev_apply_scenario` 响应载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevApplyScenarioResultDto {
    pub track: FirmwareTrack,
    pub transport_mode: DevScenarioTransportMode,
    pub online: bool,
    pub snapshot: StudioSnapshotDto,
}

/// 采集 L1/L2/L3 脱敏存储健康状态与 L4 密钥后端类型（同步便捷入口，仅供单测使用）。
#[cfg(test)]
pub fn inspect_storage_health(
    storage: &StorageEngine,
    maintenance: &StorageMaintenanceState,
    ai: &AiRuntimeState,
) -> Result<DevStorageHealthDto, CommandError> {
    let maintenance_report = maintenance.snapshot()?;
    let secret_storage_backend = ai.status().secret_storage_backend;
    inspect_storage_health_with_snapshot(storage, maintenance_report, secret_storage_backend)
}

/// 基于已预取的维护快照与密钥后端枚举，在阻塞线程池采集 SQLite 行数与磁盘占用统计。
pub(crate) fn inspect_storage_health_with_snapshot(
    storage: &StorageEngine,
    mut maintenance_report: mm3a_storage::MaintenanceReport,
    secret_storage_backend: AiSecretStorageBackend,
) -> Result<DevStorageHealthDto, CommandError> {
    let stats = storage.collect_storage_stats()?;
    maintenance_report.storage_stats = stats.clone();

    let l1_preferences_bytes = storage
        .paths()
        .and_then(|paths| fs::metadata(paths.preferences_path()).ok())
        .map_or(0, |meta| meta.len());
    let l1_budget_bytes = u64::try_from(MAX_PREFERENCES_JSON_BYTES).unwrap_or(3_072);
    let l1_within_budget = l1_preferences_bytes <= l1_budget_bytes;

    Ok(DevStorageHealthDto {
        maintenance_report,
        l1_preferences_bytes,
        l1_budget_bytes,
        l1_within_budget,
        l2_db_bytes: stats.db_bytes,
        l2_table_counts: DevL2TableCountsDto {
            peq_profiles: stats.peq_profiles,
            custom_target_curves: stats.custom_target_curves,
            room_measurements: stats.room_measurements,
            community_favorites_cache: stats.community_favorites_cache,
            ai_conversations: stats.ai_conversations,
            ai_messages: stats.ai_messages,
            app_kv_state: stats.app_kv_state,
            asset_blobs: stats.asset_blobs,
        },
        l3_blobs_bytes: stats.blobs_bytes,
        l3_cache_bytes: stats.cache_bytes,
        secret_storage_backend,
        redacted: true,
    })
}

// ============================================================================
// 核心业务辅助函数（纯函数/无 AppHandle 依赖，便于单元测试直接覆盖）
// ============================================================================

/// 严格校验合成 `.fot` 输出文件名：仅允许纯文件名（禁止目录分隔符、`..`、隐藏文件与非 `.fot` 后缀）。
pub fn validate_synthetic_fot_file_name(raw: Option<&str>) -> Result<String, CommandError> {
    let Some(candidate) = raw else {
        return Ok(DEFAULT_SYNTHETIC_FOT_NAME.to_owned());
    };
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return Err(CommandError::invalid_args(
            "合成 .fot 文件名不能为空",
            Some(json!({ "reason": "invalid_file_name" })),
        ));
    }
    if trimmed.starts_with('.')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.contains("..")
        || trimmed.contains(':')
    {
        return Err(CommandError::invalid_args(
            format!("非法文件名 `{trimmed}`：严禁包含路径分隔符、盘符或目录穿越片段"),
            Some(json!({
                "reason": "path_traversal_rejected",
                "fileName": trimmed,
            })),
        ));
    }
    let mut components = Path::new(trimmed).components();
    let is_single_normal =
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none();
    if !is_single_normal {
        return Err(CommandError::invalid_args(
            format!("非法文件名 `{trimmed}`：必须为单个纯文件名"),
            Some(json!({
                "reason": "path_traversal_rejected",
                "fileName": trimmed,
            })),
        ));
    }
    if !trimmed.to_ascii_lowercase().ends_with(".fot") {
        return Err(CommandError::invalid_args(
            format!("非法文件名 `{trimmed}`：扩展名必须为 .fot"),
            Some(json!({
                "reason": "invalid_file_extension",
                "fileName": trimmed,
            })),
        ));
    }
    Ok(trimmed.to_owned())
}

fn write_bytes_atomically_dev(path: &Path, data: &[u8]) -> Result<(), CommandError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CommandError::internal(format!(
                "创建合成固件目录 `{}` 失败：{err}",
                parent.display()
            ))
        })?;
    }
    let seq = SYNTHETIC_FOT_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(DEFAULT_SYNTHETIC_FOT_NAME);
    let tmp_path = path.with_file_name(format!(".{file_name}.tmp-{}-{seq}", std::process::id()));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(data)?;
        f.sync_all()
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(CommandError::internal(format!(
            "写入合成固件临时文件 `{}` 失败：{err}",
            tmp_path.display()
        )));
    }
    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        let fallback_res = (|| -> std::io::Result<()> {
            let mut dst = File::create(path)?;
            dst.write_all(data)?;
            dst.sync_all()
        })();
        let _ = fs::remove_file(&tmp_path);
        fallback_res.map_err(|write_err| {
            CommandError::internal(format!(
                "落盘合成固件 `{}` 失败（rename: {rename_err}; fallback: {write_err}）",
                path.display()
            ))
        })?;
    }
    Ok(())
}

/// 生成合法合成 `.fot` 容器并原子写入 `offline_builds_dir`。
pub fn build_synthetic_fot_in_dir(
    offline_builds_dir: &Path,
    file_name: Option<&str>,
) -> Result<DevSyntheticFotDto, CommandError> {
    let safe_name = validate_synthetic_fot_file_name(file_name)?;
    let bytes = build_default_synthetic_fot();
    let inspected = inspect_fot(&bytes)?;
    let out_path = offline_builds_dir.join(&safe_name);
    write_bytes_atomically_dev(&out_path, &bytes)?;

    Ok(DevSyntheticFotDto {
        path: out_path.display().to_string(),
        size_bytes: inspected.size_bytes,
        sha256: inspected.fot_sha256,
    })
}

/// 校验允许通过 `dev_control_window(SetMockOtaPhase)` 注入的 OTA 阶段名。
pub fn validate_mock_ota_phase(phase: &str) -> Result<&'static str, CommandError> {
    let trimmed = phase.trim();
    ALLOWED_MOCK_OTA_PHASES
        .iter()
        .copied()
        .find(|&allowed| allowed == trimmed)
        .ok_or_else(|| {
            CommandError::invalid_args(
                format!(
                    "非法 OTA 阶段 `{trimmed}`，允许值：{}",
                    ALLOWED_MOCK_OTA_PHASES.join(", ")
                ),
                Some(json!({
                    "reason": "invalid_ota_phase",
                    "phase": trimmed,
                })),
            )
        })
}

/// 将请求故障注入到当前进程内 `InMemoryMockTransport`；未启用 Mock 模式时明确报 `INVALID_ARGS`。
#[allow(clippy::too_many_lines)]
pub async fn apply_mock_fault(
    state: &StudioState,
    request: DevInjectMockFaultRequest,
) -> Result<DevInjectMockFaultResultDto, CommandError> {
    let Some((track, transport, controller)) = state.dev_debug().mock_transport_and_controller()
    else {
        return Err(CommandError::invalid_args(
            "当前未处于进程内 Mock 模式，请先调用 dev_switch_mock_track 或设置 MM3A_MOCK_TRACK",
            Some(json!({ "reason": "dev_mock_not_active" })),
        ));
    };

    let (fault_name, detail) = match request {
        DevInjectMockFaultRequest::HidCollision { on_cmd, actual_cmd } => {
            let target_cmd = on_cmd.unwrap_or_else(|| HidCommand::FirmwareVersion.as_u8());
            let collided_cmd = actual_cmd.unwrap_or_else(|| {
                if target_cmd == HidCommand::PreGain.as_u8() {
                    HidCommand::EqActive.as_u8()
                } else {
                    HidCommand::PreGain.as_u8()
                }
            });
            let mut frame = [0_u8; HID_REPORT_LEN];
            frame[0] = HID_REPORT_ID;
            frame[1] = HID_OP_READ;
            frame[2] = collided_cmd;
            transport.inject_hid_collision(target_cmd, frame);
            if target_cmd == HidCommand::FirmwareVersion.as_u8() {
                controller.mark_capabilities_stale();
            }
            (
                "hidCollision",
                json!({
                    "onCmd": format!("0x{target_cmd:02X}"),
                    "actualCmd": format!("0x{collided_cmd:02X}"),
                }),
            )
        }
        DevInjectMockFaultRequest::PeqBandWriteFail { band } => {
            if usize::from(band) >= PEQ_BAND_COUNT_MAX {
                return Err(CommandError::invalid_args(
                    format!("PEQ 故障注入频段索引越界：期望 0..{PEQ_BAND_COUNT_MAX}，实际 {band}"),
                    Some(json!({
                        "reason": "peq_band_index_out_of_range",
                        "band": band,
                    })),
                ));
            }
            transport.fail_peq_band_write(Some(band));
            ("peqBandWriteFail", json!({ "band": band }))
        }
        DevInjectMockFaultRequest::OtaBlockError {
            block_index,
            status,
        } => {
            if usize::from(block_index) >= FOT_BLOCKS {
                return Err(CommandError::invalid_args(
                    format!("OTA 块索引越界：期望 0..{FOT_BLOCKS}，实际 {block_index}"),
                    Some(json!({
                        "reason": "ota_block_index_out_of_range",
                        "blockIndex": block_index,
                    })),
                ));
            }
            transport.inject_ota_block_error(usize::from(block_index), status);
            (
                "otaBlockError",
                json!({
                    "blockIndex": block_index,
                    "status": format!("0x{status:02X}"),
                }),
            )
        }
        DevInjectMockFaultRequest::OtaWrongAckSeq {
            block_index,
            wrong_seq,
        } => {
            if usize::from(block_index) >= FOT_BLOCKS {
                return Err(CommandError::invalid_args(
                    format!("OTA 块索引越界：期望 0..{FOT_BLOCKS}，实际 {block_index}"),
                    Some(json!({
                        "reason": "ota_block_index_out_of_range",
                        "blockIndex": block_index,
                    })),
                ));
            }
            #[allow(clippy::cast_possible_truncation)]
            let expected_seq =
                ((usize::from(block_index) + usize::from(OTA_DATA_SEQ_START)) & 0xFF) as u8;
            let injected_seq = wrong_seq.unwrap_or_else(|| expected_seq.wrapping_add(1));
            transport.inject_ota_wrong_ack_seq(usize::from(block_index), injected_seq);
            (
                "otaWrongAckSeq",
                json!({
                    "blockIndex": block_index,
                    "expectedSeq": format!("0x{expected_seq:02X}"),
                    "injectedSeq": format!("0x{injected_seq:02X}"),
                }),
            )
        }
        DevInjectMockFaultRequest::BleGaiaTimeout { enabled } => {
            transport.set_ble_gaia_timeout(enabled);
            ("bleGaiaTimeout", json!({ "enabled": enabled }))
        }
        DevInjectMockFaultRequest::NegotiatedMtu { mtu } => {
            if mtu == 0 {
                return Err(CommandError::invalid_args(
                    "NegotiatedMtu 必须大于 0",
                    Some(json!({ "reason": "invalid_mtu", "mtu": mtu })),
                ));
            }
            let rebuilt =
                Arc::new(InMemoryMockTransport::new(track).with_negotiated_mtu(usize::from(mtu)));
            let (had_hid, had_ble) = controller.transport_status().await;
            if had_hid {
                let hid: Arc<dyn HidTransport> = Arc::clone(&rebuilt) as Arc<dyn HidTransport>;
                controller.attach_hid(hid).await;
            }
            if had_ble {
                let ble: Arc<dyn BleTransport> = Arc::clone(&rebuilt) as Arc<dyn BleTransport>;
                controller.attach_ble(ble).await;
            }
            state.dev_debug().replace_mock_transport(rebuilt);
            let _ = controller.probe_capabilities().await;
            ("negotiatedMtu", json!({ "mtu": mtu, "track": track }))
        }
        DevInjectMockFaultRequest::PushStaleHidReport { cmd, count } => {
            let stale_cmd = cmd.unwrap_or_else(|| HidCommand::PreGain.as_u8());
            let push_count = usize::from(count.unwrap_or(1).clamp(1, 128));
            let mut frame = [0_u8; HID_REPORT_LEN];
            frame[0] = HID_REPORT_ID;
            frame[1] = HID_OP_READ;
            frame[2] = stale_cmd;
            frame[3] = 0xDE;
            frame[4] = 0xAD;
            for _ in 0..push_count {
                transport.push_stale_hid_report(frame);
            }
            (
                "pushStaleHidReport",
                json!({
                    "cmd": format!("0x{stale_cmd:02X}"),
                    "count": push_count,
                }),
            )
        }
    };

    state.record_dev_trace(
        "dev",
        "dev_inject_mock_fault",
        true,
        None,
        None,
        None,
        json!({
            "fault": fault_name,
            "detail": detail,
        }),
    );

    Ok(DevInjectMockFaultResultDto {
        applied: true,
        fault: fault_name.to_owned(),
        detail,
    })
}

fn collect_window_states(app: &AppHandle) -> Vec<DevWindowStateDto> {
    #[cfg(desktop)]
    {
        use tauri::Manager;
        let mut list: Vec<DevWindowStateDto> = app
            .webview_windows()
            .into_iter()
            .map(|(label, win)| DevWindowStateDto {
                label,
                visible: win.is_visible().unwrap_or(false),
                focused: win.is_focused().unwrap_or(false),
                title: win.title().unwrap_or_default(),
            })
            .collect();
        list.sort_by(|a, b| a.label.cmp(&b.label));
        list
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Vec::new()
    }
}

/// 更新内存态模拟 OTA 阶段并返回新快照（供 `dev_control_window(SetMockOtaPhase)` 与测试共用）。
pub fn apply_mock_ota_phase(
    state: &StudioState,
    phase: &str,
) -> Result<StudioSnapshotDto, CommandError> {
    let valid_phase = validate_mock_ota_phase(phase)?;
    let hold_remaining = if valid_phase == "post_commit_hold" {
        OTA_MIN_POST_COMMIT_HOLD_MS
    } else {
        0
    };
    let snap = state.set_dev_mock_ota_phase(valid_phase, hold_remaining);
    state.record_dev_trace(
        "dev",
        "dev_control_window",
        true,
        None,
        Some(snap.revision),
        None,
        json!({
            "action": "setMockOtaPhase",
            "phase": valid_phase,
            "holdRemainingMs": hold_remaining,
        }),
    );
    Ok(snap)
}

// ============================================================================
// 9 个 Dev-Only Tauri Commands（未启用 `dev-debug` 时完全不编译不注册）
// ============================================================================

#[tauri::command]
pub async fn dev_dump_diagnostics(
    app: AppHandle,
    state: State<'_, StudioState>,
) -> Result<DevDiagnosticsDumpDto, CommandError> {
    let windows = collect_window_states(&app);
    state.dev_dump_diagnostics_async(windows).await
}

// 保持全部 Dev-Only Tauri Command 统一返回 `Result<T, CommandError>` 契约。
#[allow(clippy::unnecessary_wraps)]
#[tauri::command]
pub fn dev_get_trace(
    state: State<'_, StudioState>,
    limit: Option<usize>,
    kind: Option<String>,
) -> Result<DevTraceResponseDto, CommandError> {
    Ok(state.dev_debug().get_trace(limit, kind.as_deref()))
}

// 保持全部 Dev-Only Tauri Command 统一返回 `Result<T, CommandError>` 契约。
#[allow(clippy::unnecessary_wraps)]
#[tauri::command]
pub fn dev_clear_trace(
    state: State<'_, StudioState>,
) -> Result<DevClearTraceResultDto, CommandError> {
    Ok(state.dev_debug().clear_trace())
}

#[tauri::command]
pub async fn dev_switch_mock_track(
    app: AppHandle,
    state: State<'_, StudioState>,
    track: FirmwareTrack,
) -> Result<StudioSnapshotDto, CommandError> {
    let snapshot = state.dev_switch_mock_track_async(track).await?;
    commands::broadcast_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn dev_inject_mock_fault(
    state: State<'_, StudioState>,
    request: DevInjectMockFaultRequest,
) -> Result<DevInjectMockFaultResultDto, CommandError> {
    apply_mock_fault(&state, request).await
}

#[tauri::command]
pub async fn dev_build_synthetic_fot(
    state: State<'_, StudioState>,
    file_name: Option<String>,
) -> Result<DevSyntheticFotDto, CommandError> {
    state.dev_build_synthetic_fot_async(file_name).await
}

#[tauri::command]
pub fn dev_control_window(
    app: AppHandle,
    state: State<'_, StudioState>,
    request: DevWindowControlRequest,
) -> Result<DevWindowControlResultDto, CommandError> {
    #[cfg(not(desktop))]
    {
        let _ = (app, state, request);
        Err(CommandError::unsupported_platform_capability(
            "dev_window_control",
            "unsupported_platform",
            "当前移动平台不支持桌面窗口控制",
        ))
    }
    #[cfg(desktop)]
    {
        let mut updated_snapshot = None;
        let action_label = match request {
            DevWindowControlRequest::Query => "query",
            DevWindowControlRequest::ShowPopover => {
                crate::tray::show_popover_window(&app)?;
                "showPopover"
            }
            DevWindowControlRequest::HidePopover => {
                crate::tray::hide_popover_window(&app)?;
                "hidePopover"
            }
            DevWindowControlRequest::ShowMascot => {
                let _ = crate::mascot::summon_desktop_mascot(&app, None)?;
                "showMascot"
            }
            DevWindowControlRequest::HideMascot => {
                let _ = crate::mascot::recall_desktop_mascot(&app);
                "hideMascot"
            }
            DevWindowControlRequest::FocusMain => {
                crate::tray::focus_main_window(&app)?;
                "focusMain"
            }
            DevWindowControlRequest::SetMockOtaPhase { phase } => {
                let snap = apply_mock_ota_phase(&state, &phase)?;
                commands::broadcast_snapshot(&app, &snap);
                updated_snapshot = Some(snap);
                "setMockOtaPhase"
            }
        };
        let windows = collect_window_states(&app);
        if updated_snapshot.is_none() {
            state.record_dev_trace(
                "dev",
                "dev_control_window",
                true,
                None,
                None,
                None,
                json!({
                    "action": action_label,
                    "windowCount": windows.len(),
                }),
            );
        }
        Ok(DevWindowControlResultDto {
            windows,
            snapshot: updated_snapshot,
        })
    }
}

#[tauri::command]
pub async fn dev_inspect_storage_health(
    state: State<'_, StudioState>,
    storage: State<'_, Arc<StorageEngine>>,
    maintenance: State<'_, StorageMaintenanceState>,
    ai: State<'_, Arc<AiRuntimeState>>,
) -> Result<DevStorageHealthDto, CommandError> {
    let maintenance_report = maintenance.snapshot()?;
    let secret_storage_backend = ai.status_async().await.secret_storage_backend;
    let storage_clone = Arc::clone(&storage);
    let report = tokio::task::spawn_blocking(move || {
        inspect_storage_health_with_snapshot(
            storage_clone.as_ref(),
            maintenance_report,
            secret_storage_backend,
        )
    })
    .await
    .map_err(|err| CommandError::internal(format!("异步检查存储健康任务异常：{err}")))??;
    state.record_dev_trace(
        "dev",
        "dev_inspect_storage_health",
        true,
        None,
        None,
        None,
        json!({
            "l1PreferencesBytes": report.l1_preferences_bytes,
            "l1WithinBudget": report.l1_within_budget,
            "l2DbBytes": report.l2_db_bytes,
            "l3BlobsBytes": report.l3_blobs_bytes,
            "l3CacheBytes": report.l3_cache_bytes,
            "secretStorageBackend": report.secret_storage_backend,
            "dbIntegrityOk": report.maintenance_report.db_integrity_ok,
        }),
    );
    Ok(report)
}

#[tauri::command]
pub async fn dev_apply_scenario(
    app: AppHandle,
    state: State<'_, StudioState>,
    request: DevApplyScenarioRequest,
) -> Result<DevApplyScenarioResultDto, CommandError> {
    let result = state.dev_apply_scenario_async(request).await?;
    commands::broadcast_snapshot(&app, &result.snapshot);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_inspect_storage_health_reports_tiered_stats_without_leaking_secrets() {
        let storage = Arc::new(StorageEngine::open_in_memory().expect("in-memory storage"));
        let initial_report = storage
            .run_maintenance_now(env!("CARGO_PKG_VERSION"), false)
            .expect("initial maintenance report");
        let maintenance = StorageMaintenanceState::new(initial_report);
        let secret_marker = "sk-top-secret-never-leak-987654321";

        let tmp_dir =
            std::env::temp_dir().join(format!("mm3a-dev-health-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);
        let secrets_path = tmp_dir.join("ai-secrets.json");
        let ai = AiRuntimeState::new_with_keyring(
            Arc::clone(&storage),
            Arc::new(mm3a_community::UnavailableKeyringBackend),
            Some(secrets_path),
        );
        let _ = ai
            .upsert_profile(mm3a_ai::UpsertAiProfileRequest {
                id: Some("dev-health-profile".to_owned()),
                name: "Test Provider".to_owned(),
                provider_kind: mm3a_ai::AiProviderKind::OpenAiResponses,
                base_url: "https://api.openai.com/v1".to_owned(),
                model: "gpt-5-mini".to_owned(),
                available_models: vec!["gpt-5-mini".to_owned()],
                timeout_ms: mm3a_ai::DEFAULT_AI_TIMEOUT_MS,
                api_key: Some(secret_marker.to_owned()),
                clear_api_key: false,
                set_active: true,
            })
            .expect("save ai profile with secret");

        let health =
            inspect_storage_health(&storage, &maintenance, &ai).expect("inspect storage health");
        assert!(health.redacted);
        assert!(health.maintenance_report.db_integrity_ok);
        assert!(health.l1_within_budget);
        assert_eq!(
            health.secret_storage_backend,
            AiSecretStorageBackend::IsolatedFile
        );
        assert!(health.l2_table_counts.app_kv_state >= 1);

        let serialized = serde_json::to_string(&health).expect("serialize health");
        assert!(!serialized.contains(secret_marker));
        assert!(!serialized.contains("sk-top-secret"));
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[tokio::test]
    async fn dev_apply_scenario_switches_track_transport_and_online_state() {
        let state = StudioState::default();

        let usb_full = state
            .dev_apply_scenario_async(DevApplyScenarioRequest {
                track: FirmwareTrack::V2Full,
                transport_mode: DevScenarioTransportMode::UsbHid,
                online: true,
            })
            .await
            .expect("usb_hid v2-full scenario");
        assert!(usb_full.snapshot.connected);
        assert_eq!(usb_full.snapshot.firmware_track, FirmwareTrack::V2Full);
        assert_eq!(usb_full.snapshot.transport_mode, "usb_hid");
        assert_eq!(usb_full.snapshot.capabilities.max_peq_bands, 18);

        let ble_lite = state
            .dev_apply_scenario_async(DevApplyScenarioRequest {
                track: FirmwareTrack::V2Lite,
                transport_mode: DevScenarioTransportMode::BleGatt,
                online: true,
            })
            .await
            .expect("ble_gatt v2-lite scenario");
        assert!(ble_lite.snapshot.connected);
        assert_eq!(ble_lite.snapshot.firmware_track, FirmwareTrack::V2Lite);
        assert_eq!(ble_lite.snapshot.transport_mode, "ble_gaia");
        assert_eq!(ble_lite.snapshot.capabilities.max_peq_bands, 8);
        assert!(!ble_lite.snapshot.can_control_off_timer);

        let dual_debug = state
            .dev_apply_scenario_async(DevApplyScenarioRequest {
                track: FirmwareTrack::V2Debug,
                transport_mode: DevScenarioTransportMode::UsbAndBle,
                online: true,
            })
            .await
            .expect("usb_and_ble v2-debug scenario");
        assert!(dual_debug.snapshot.connected);
        assert_eq!(dual_debug.snapshot.firmware_track, FirmwareTrack::V2Debug);
        assert_eq!(dual_debug.snapshot.transport_mode, "usb_hid+ble_gaia");

        let offline_stock = state
            .dev_apply_scenario_async(DevApplyScenarioRequest {
                track: FirmwareTrack::Stock125,
                transport_mode: DevScenarioTransportMode::UsbAndBle,
                online: false,
            })
            .await
            .expect("offline scenario");
        assert!(!offline_stock.online);
        assert!(!offline_stock.snapshot.connected);
        assert_eq!(offline_stock.snapshot.transport_mode, "disconnected");
    }

    #[test]
    fn dev_window_control_request_supports_mascot_and_three_window_actions() {
        let cases = [
            (r#"{"action":"query"}"#, DevWindowControlRequest::Query),
            (
                r#"{"action":"showPopover"}"#,
                DevWindowControlRequest::ShowPopover,
            ),
            (
                r#"{"action":"hidePopover"}"#,
                DevWindowControlRequest::HidePopover,
            ),
            (
                r#"{"action":"showMascot"}"#,
                DevWindowControlRequest::ShowMascot,
            ),
            (
                r#"{"action":"hideMascot"}"#,
                DevWindowControlRequest::HideMascot,
            ),
            (
                r#"{"action":"focusMain"}"#,
                DevWindowControlRequest::FocusMain,
            ),
            (
                r#"{"action":"setMockOtaPhase","phase":"streaming"}"#,
                DevWindowControlRequest::SetMockOtaPhase {
                    phase: "streaming".to_owned(),
                },
            ),
        ];

        for (raw_json, expected) in cases {
            let parsed: DevWindowControlRequest =
                serde_json::from_str(raw_json).expect("valid DevWindowControlRequest json");
            assert_eq!(parsed, expected);
            let encoded = serde_json::to_string(&parsed).expect("serialize request");
            let reparsed: DevWindowControlRequest =
                serde_json::from_str(&encoded).expect("round-trip request");
            assert_eq!(reparsed, expected);
        }

        let invalid = serde_json::from_str::<DevWindowControlRequest>(r#"{"action":"destroyAll"}"#);
        assert!(invalid.is_err());
    }

    #[test]
    fn tauri_dev_conf_preserves_macos_native_glass_window_overrides() {
        let dev_conf: Value =
            serde_json::from_str(include_str!("../tauri.dev.conf.json")).expect("valid dev conf");
        let macos_conf: Value = serde_json::from_str(include_str!("../tauri.macos.conf.json"))
            .expect("valid macos conf");

        // `tauri.dev.conf.json` 严禁定义 app.windows 数组，否则 JSON Merge Patch 会整体擦除 macOS 透明与 Overlay 标题栏配置。
        assert!(
            dev_conf["app"].get("windows").is_none(),
            "tauri.dev.conf.json must not override app.windows"
        );
        assert_eq!(dev_conf["productName"], "MM3A Studio [DEV]");
        assert_eq!(macos_conf["app"]["windows"][0]["visible"], false);
        assert_eq!(macos_conf["app"]["windows"][0]["transparent"], true);
        assert_eq!(macos_conf["app"]["windows"][0]["titleBarStyle"], "Overlay");
        assert_eq!(macos_conf["app"]["windows"][0]["hiddenTitle"], true);
    }

    #[test]
    fn tauri_dev_bundle_conf_preserves_macos_glass_and_strict_csp() {
        let bundle_conf: Value =
            serde_json::from_str(include_str!("../tauri.dev-bundle.conf.json"))
                .expect("valid dev bundle conf");

        // 严禁定义 app.windows 数组，避免 JSON Merge Patch 擦除 macOS 透明与 Overlay 标题栏。
        assert!(
            bundle_conf["app"].get("windows").is_none(),
            "tauri.dev-bundle.conf.json must not override app.windows"
        );
        let before_build = bundle_conf["build"]["beforeBuildCommand"]
            .as_str()
            .expect("beforeBuildCommand must be string");
        assert!(
            before_build.contains("MM3A_DEV_BUNDLE=1"),
            "dev bundle config must opt into MM3A_DEV_BUNDLE=1"
        );
        let csp = bundle_conf["app"]["security"]["csp"]
            .as_str()
            .expect("strict CSP must be present");
        assert!(csp.contains("default-src 'self'"));
        assert!(!csp.contains("unsafe-eval"));
    }
}
