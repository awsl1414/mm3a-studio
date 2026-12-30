//! Tauri 宿主侧 AI 基座运行时状态管理与 `0o600` 权限脱敏持久化。
//!
//! 安全隔离约束：
//! - 本模块不依赖、不持有任何硬件 HID/BLE/OTA/Flash 写入控制器；
//! - `ai_config.json` 在 Unix 平台强制目录 `0o700`、文件 `0o600` 并通过临时文件 + `sync_all` + 原子重命名落盘；
//! - 任何 IPC 返回载荷均绝不携带明文 API Key，仅暴露 `hasApiKey` 与末尾 4 位掩码 `apiKeyMask`。

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use mm3a_ai::{
    AiConfig, AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiError,
    AiMascotReply, AiMascotRequest, AiOrchestrator, AiPeqRequest, AiPeqSuggestion, AiProviderKind,
    AiSecretKey, REDACTED_API_KEY,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::dto::{AiStatusDto, SaveAiConfigRequest};
use crate::error::CommandError;

pub const AI_CONFIG_FILE_NAME: &str = "ai_config.json";
const AI_CONFIG_SCHEMA_VERSION: u32 = 1;
static AI_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedAiConfigFile {
    schema_version: u32,
    enabled: bool,
    provider_kind: AiProviderKind,
    base_url: String,
    model: String,
    timeout_ms: u64,
    enable_mascot_chat: bool,
    enable_peq_assistant: bool,
    enable_diagnostics: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key: Option<String>,
}

impl fmt::Debug for PersistedAiConfigFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedAiConfigFile")
            .field("schema_version", &self.schema_version)
            .field("enabled", &self.enabled)
            .field("provider_kind", &self.provider_kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("enable_mascot_chat", &self.enable_mascot_chat)
            .field("enable_peq_assistant", &self.enable_peq_assistant)
            .field("enable_diagnostics", &self.enable_diagnostics)
            .field("api_key", &self.api_key.as_ref().map(|_| REDACTED_API_KEY))
            .finish()
    }
}

impl PersistedAiConfigFile {
    fn from_config(cfg: &AiConfig) -> Self {
        Self {
            schema_version: AI_CONFIG_SCHEMA_VERSION,
            enabled: cfg.enabled,
            provider_kind: cfg.provider_kind,
            base_url: cfg.base_url.clone(),
            model: cfg.model.clone(),
            timeout_ms: cfg.timeout_ms,
            enable_mascot_chat: cfg.enable_mascot_chat,
            enable_peq_assistant: cfg.enable_peq_assistant,
            enable_diagnostics: cfg.enable_diagnostics,
            api_key: if cfg.api_key.is_empty() {
                None
            } else {
                Some(cfg.api_key.expose().to_owned())
            },
        }
    }

    fn into_config(self) -> AiConfig {
        AiConfig {
            enabled: self.enabled,
            provider_kind: self.provider_kind,
            base_url: self.base_url,
            model: self.model,
            timeout_ms: self.timeout_ms,
            enable_mascot_chat: self.enable_mascot_chat,
            enable_peq_assistant: self.enable_peq_assistant,
            enable_diagnostics: self.enable_diagnostics,
            api_key: self
                .api_key
                .map_or_else(AiSecretKey::default, AiSecretKey::new),
        }
    }
}

/// 宿主侧 AI 运行时状态容器（仅读建议输出 + 受控配置落盘）。
pub struct AiRuntimeState {
    orchestrator: AiOrchestrator,
    file_path: Option<PathBuf>,
    io_lock: Mutex<()>,
}

impl fmt::Debug for AiRuntimeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AiRuntimeState")
            .field("orchestrator", &self.orchestrator)
            .field("file_path", &self.file_path)
            .finish_non_exhaustive()
    }
}

impl AiRuntimeState {
    /// 创建运行时状态并在磁盘文件存在时恢复已保存的 AI 配置。
    pub fn new(file_path: Option<PathBuf>) -> Self {
        let initial_cfg = file_path
            .as_deref()
            .and_then(|path| match read_config_file(path) {
                Ok(Some(cfg)) => Some(cfg),
                Ok(None) => None,
                Err(err) => {
                    eprintln!(
                        "读取 AI 配置文件 `{}` 失败，回退至默认离线规则引擎：{err}",
                        path.display()
                    );
                    None
                }
            })
            .unwrap_or_default();

        Self {
            orchestrator: AiOrchestrator::new(initial_cfg),
            file_path,
            io_lock: Mutex::new(()),
        }
    }

    pub fn status(&self) -> AiStatusDto {
        self.orchestrator.status()
    }

    pub fn save_config(&self, req: SaveAiConfigRequest) -> Result<AiStatusDto, CommandError> {
        let current = self.orchestrator.config();
        let next_api_key = if req.clear_api_key {
            AiSecretKey::default()
        } else if let Some(raw_key) = req.api_key {
            let trimmed = raw_key.trim();
            if trimmed.is_empty() {
                current.api_key
            } else {
                AiSecretKey::new(trimmed)
            }
        } else {
            current.api_key
        };

        let next_cfg = AiConfig {
            enabled: req.enabled,
            provider_kind: req.provider_kind,
            base_url: req.base_url.trim().to_owned(),
            model: req.model.trim().to_owned(),
            timeout_ms: req.timeout_ms,
            enable_mascot_chat: req.enable_mascot_chat,
            enable_peq_assistant: req.enable_peq_assistant,
            enable_diagnostics: req.enable_diagnostics,
            api_key: next_api_key,
        };

        let status = self
            .orchestrator
            .update_config(next_cfg.clone())
            .map_err(ai_error_to_command_error)?;

        if let Some(path) = &self.file_path {
            let _guard = self
                .io_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            write_config_file_atomic(path, &next_cfg)?;
        }

        Ok(status)
    }

    pub async fn test_connection(&self) -> Result<AiConnectionTestResult, CommandError> {
        self.orchestrator
            .test_connection()
            .await
            .map_err(ai_error_to_command_error)
    }

    pub async fn mascot_interact(
        &self,
        req: &AiMascotRequest,
    ) -> Result<AiMascotReply, CommandError> {
        self.orchestrator
            .mascot_interact(req)
            .await
            .map_err(ai_error_to_command_error)
    }

    pub async fn suggest_peq(&self, req: &AiPeqRequest) -> Result<AiPeqSuggestion, CommandError> {
        self.orchestrator
            .suggest_peq(req)
            .await
            .map_err(ai_error_to_command_error)
    }

    pub async fn diagnose_issue(
        &self,
        req: &AiDiagnosticRequest,
    ) -> Result<AiDiagnosticAdvice, CommandError> {
        self.orchestrator
            .diagnose_issue(req)
            .await
            .map_err(ai_error_to_command_error)
    }
}

/// 将 `mm3a_ai::AiError` 映射为前端可识别的结构化 `CommandError`（绝不暴露明文 API Key）。
pub fn ai_error_to_command_error(err: AiError) -> CommandError {
    let message = err.to_string();
    match err {
        AiError::Disabled { capability } => CommandError::invalid_args(
            message,
            Some(json!({
                "reason": "ai_capability_disabled",
                "capability": capability,
            })),
        ),
        AiError::InvalidConfig { field, reason } => CommandError::invalid_args(
            message,
            Some(json!({
                "reason": "ai_invalid_config",
                "field": field,
                "detail": reason,
            })),
        ),
        AiError::ApiKeyMissing { provider } => CommandError::invalid_args(
            message,
            Some(json!({
                "reason": "ai_api_key_missing",
                "provider": provider,
            })),
        ),
        AiError::Timeout { timeout_ms } => CommandError::transport_io(
            message,
            Some(json!({
                "reason": "ai_timeout",
                "timeoutMs": timeout_ms,
            })),
        ),
        AiError::Transport { .. } => CommandError::transport_io(
            message,
            Some(json!({
                "reason": "ai_transport_error",
            })),
        ),
        AiError::HttpStatus { status, .. } => CommandError::protocol_error(
            message,
            Some(json!({
                "reason": "ai_http_status",
                "status": status,
            })),
        ),
        AiError::ProtocolDecode { .. } => CommandError::protocol_error(
            message,
            Some(json!({
                "reason": "ai_protocol_decode",
            })),
        ),
        AiError::GuardRejected { reason } => CommandError::protocol_error(
            message,
            Some(json!({
                "reason": "ai_guard_rejected",
                "detail": reason,
            })),
        ),
        AiError::ClientFeatureDisabled | AiError::ClientBuild { .. } => {
            CommandError::internal(message)
        }
    }
}

fn read_config_file(path: &Path) -> Result<Option<AiConfig>, String> {
    let raw = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.to_string()),
    };

    let persisted: PersistedAiConfigFile =
        serde_json::from_slice(&raw).map_err(|err| format!("JSON 格式损坏：{err}"))?;
    if persisted.schema_version != AI_CONFIG_SCHEMA_VERSION {
        return Err(format!(
            "不支持的配置版本号 {}（期望 {AI_CONFIG_SCHEMA_VERSION}）",
            persisted.schema_version
        ));
    }

    let cfg = persisted.into_config();
    cfg.validate_for_save().map_err(|err| err.to_string())?;
    Ok(Some(cfg))
}

fn write_config_file_atomic(path: &Path, cfg: &AiConfig) -> Result<(), CommandError> {
    let payload = PersistedAiConfigFile::from_config(cfg);
    let encoded = serde_json::to_vec_pretty(&payload)
        .map_err(|err| CommandError::internal(format!("序列化 AI 配置失败：{err}")))?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| CommandError::internal(format!("创建 AI 配置目录失败：{err}")))?;
        enforce_dir_permissions_0700(parent)?;
    }

    let seq = AI_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        ".{}.{}.{seq}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(AI_CONFIG_FILE_NAME),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // 创建瞬间即锁定 0o600，杜绝落盘前的宽权限窗口。
        options.mode(0o600);
    }

    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = options.open(&tmp_path)?;
        file.write_all(&encoded)?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(CommandError::internal(format!(
            "写入临时 AI 配置文件失败：{err}"
        )));
    }

    enforce_file_permissions_0600(&tmp_path)?;

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(CommandError::internal(format!(
            "原子替换 AI 配置文件失败：{rename_err}"
        )));
    }

    Ok(())
}

#[cfg(unix)]
fn enforce_dir_permissions_0700(dir: &Path) -> Result<(), CommandError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .map_err(|err| CommandError::internal(format!("设置 AI 配置目录权限 0700 失败：{err}")))
}

#[cfg(not(unix))]
fn enforce_dir_permissions_0700(_dir: &Path) -> Result<(), CommandError> {
    Ok(())
}

#[cfg(unix)]
fn enforce_file_permissions_0600(file: &Path) -> Result<(), CommandError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(file, fs::Permissions::from_mode(0o600))
        .map_err(|err| CommandError::internal(format!("设置 AI 配置文件权限 0600 失败：{err}")))
}

#[cfg(not(unix))]
fn enforce_file_permissions_0600(_file: &Path) -> Result<(), CommandError> {
    Ok(())
}
