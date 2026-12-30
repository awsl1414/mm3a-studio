//! `mm3a-storage` 统一强类型错误与稳定机器码枚举。

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// `mm3a-storage` 返回结果的统一别名。
pub type StorageResult<T> = Result<T, StorageError>;

/// 跨进程与前后端共享的稳定存储错误机器码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StorageErrorCode {
    StorageIo,
    StorageCorrupt,
    StorageMigrationFailed,
    StorageUnsupportedSchema,
    StorageBlobTooLarge,
    StorageInvalidMime,
    StorageNotFound,
    StorageBusy,
    StorageInvalidInput,
    StorageSecretLeakBlocked,
    StorageSerialization,
    StoragePathUnsafe,
}

impl StorageErrorCode {
    /// 返回大写下划线格式的稳定错误码字符串。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StorageIo => "STORAGE_IO",
            Self::StorageCorrupt => "STORAGE_CORRUPT",
            Self::StorageMigrationFailed => "STORAGE_MIGRATION_FAILED",
            Self::StorageUnsupportedSchema => "STORAGE_UNSUPPORTED_SCHEMA",
            Self::StorageBlobTooLarge => "STORAGE_BLOB_TOO_LARGE",
            Self::StorageInvalidMime => "STORAGE_INVALID_MIME",
            Self::StorageNotFound => "STORAGE_NOT_FOUND",
            Self::StorageBusy => "STORAGE_BUSY",
            Self::StorageInvalidInput => "STORAGE_INVALID_INPUT",
            Self::StorageSecretLeakBlocked => "STORAGE_SECRET_LEAK_BLOCKED",
            Self::StorageSerialization => "STORAGE_SERIALIZATION",
            Self::StoragePathUnsafe => "STORAGE_PATH_UNSAFE",
        }
    }
}

/// 分级存储引擎结构化错误枚举（全链路零 `panic!`）。
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("存储 I/O 错误（{context}）：{source}")]
    Io {
        context: &'static str,
        #[source]
        source: std::io::Error,
    },

    #[error("无法解析平台默认目录：{reason}")]
    MissingBaseDirectory { reason: String },

    #[error("SQLite 数据库损坏或完整性体检失败：{detail}")]
    CorruptDatabase { detail: String },

    #[error("数据库 Schema 版本不受支持：发现 v{found}，当前仅支持最高 v{supported}（拒绝降级）")]
    UnsupportedSchemaVersion { found: u32, supported: u32 },

    #[error("数据库 Schema 迁移失败（目标 v{target_version}）：{detail}")]
    MigrationFailed { target_version: u32, detail: String },

    #[error("数据库被其他进程或事务占用（重试 {attempts} 次后仍返回 SQLITE_BUSY）：{detail}")]
    Busy { attempts: u8, detail: String },

    #[error("SQLite 执行错误（{operation}）：{source}")]
    Sqlite {
        operation: &'static str,
        #[source]
        source: rusqlite::Error,
    },

    #[error("存储连接互斥锁处于异常中毒状态（{context}）")]
    LockPoisoned { context: &'static str },

    #[error("二进制资产体积超限：实际 {actual} B，上限 {max} B")]
    BlobTooLarge { actual: usize, max: usize },

    #[error("二进制资产类型或内容校验未通过：{reason}")]
    InvalidMime { reason: String },

    #[error("未找到目标记录（{entity}：{key}）")]
    NotFound { entity: &'static str, key: String },

    #[error("输入参数不合法（{field}）：{reason}")]
    InvalidInput { field: &'static str, reason: String },

    #[error("检测到疑似明文密钥或认证凭据（命中规则 `{rule}`），已阻止写入业务数据库")]
    SecretLeakBlocked { rule: &'static str },

    #[error("JSON 序列化/反序列化失败（{context}）：{source}")]
    Serialization {
        context: &'static str,
        #[source]
        source: serde_json::Error,
    },

    #[error("检测到非法或不安全的资产路径：{reason}")]
    UnsafePath { reason: String },
}

impl StorageError {
    /// 将具体错误变体映射为稳定机器码。
    pub const fn code(&self) -> StorageErrorCode {
        match self {
            Self::Io { .. }
            | Self::MissingBaseDirectory { .. }
            | Self::Sqlite { .. }
            | Self::LockPoisoned { .. } => StorageErrorCode::StorageIo,
            Self::CorruptDatabase { .. } => StorageErrorCode::StorageCorrupt,
            Self::MigrationFailed { .. } => StorageErrorCode::StorageMigrationFailed,
            Self::UnsupportedSchemaVersion { .. } => StorageErrorCode::StorageUnsupportedSchema,
            Self::BlobTooLarge { .. } => StorageErrorCode::StorageBlobTooLarge,
            Self::InvalidMime { .. } => StorageErrorCode::StorageInvalidMime,
            Self::NotFound { .. } => StorageErrorCode::StorageNotFound,
            Self::Busy { .. } => StorageErrorCode::StorageBusy,
            Self::InvalidInput { .. } => StorageErrorCode::StorageInvalidInput,
            Self::SecretLeakBlocked { .. } => StorageErrorCode::StorageSecretLeakBlocked,
            Self::Serialization { .. } => StorageErrorCode::StorageSerialization,
            Self::UnsafePath { .. } => StorageErrorCode::StoragePathUnsafe,
        }
    }

    /// 构造 I/O 错误。
    pub const fn io(context: &'static str, source: std::io::Error) -> Self {
        Self::Io { context, source }
    }

    /// 构造输入校验错误。
    pub fn invalid_input(field: &'static str, reason: impl Into<String>) -> Self {
        Self::InvalidInput {
            field,
            reason: reason.into(),
        }
    }

    /// 构造记录未找到错误。
    pub fn not_found(entity: &'static str, key: impl Into<String>) -> Self {
        Self::NotFound {
            entity,
            key: key.into(),
        }
    }

    /// 将 `rusqlite::Error` 规范分类为 `Busy`、`CorruptDatabase` 或通用 `Sqlite` 错误。
    pub fn from_sqlite(operation: &'static str, err: rusqlite::Error) -> Self {
        if is_sqlite_busy(&err) {
            return Self::Busy {
                attempts: 1,
                detail: err.to_string(),
            };
        }
        if is_sqlite_corrupt(&err) {
            return Self::CorruptDatabase {
                detail: format!("{operation}: {err}"),
            };
        }
        Self::Sqlite {
            operation,
            source: err,
        }
    }
}

/// 判断 `rusqlite::Error` 是否属于可重试的锁竞争（`SQLITE_BUSY` / `SQLITE_LOCKED`）。
pub const fn is_sqlite_busy(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code: rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked,
                ..
            },
            _
        )
    )
}

/// 判断 `rusqlite::Error` 是否指示底层数据库页损坏或非合法 SQLite 文件。
pub const fn is_sqlite_corrupt(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code: rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase,
                ..
            },
            _
        )
    )
}
