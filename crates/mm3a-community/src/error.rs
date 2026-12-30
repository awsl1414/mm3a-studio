//! 社区 API 客户端、契约校验与安全钳位器的结构化错误定义。

use thiserror::Error;

/// MOONDROP Hub 社区 API 模型、鉴权刷新与客户端返回的统一错误枚举。
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommunityError {
    #[error("HTTP 客户端初始化失败：{message}")]
    ClientBuild { message: String },

    #[error("请求超时（端点：{endpoint}）")]
    Timeout { endpoint: String },

    #[error("未授权（HTTP 401，端点：{endpoint}）：{message}")]
    Unauthorized { endpoint: String, message: String },

    #[error("访问被拒绝（HTTP 403，端点：{endpoint}）：{message}")]
    Forbidden { endpoint: String, message: String },

    #[error("资源不存在（HTTP 404，端点：{endpoint}）：{message}")]
    NotFound { endpoint: String, message: String },

    #[error(
        "触发频率限制（HTTP 429，端点：{endpoint}，重试等待：{retry_after_secs:?}s）：{message}"
    )]
    RateLimited {
        endpoint: String,
        retry_after_secs: Option<u64>,
        message: String,
    },

    #[error("服务端错误（HTTP {status}，端点：{endpoint}）：{message}")]
    ServerError {
        endpoint: String,
        status: u16,
        message: String,
    },

    #[error("HTTP 异常响应（状态码 {status}，端点：{endpoint}）：{message}")]
    HttpStatus {
        endpoint: String,
        status: u16,
        message: String,
    },

    #[error("响应解码失败（端点：{endpoint}）：{message}")]
    Decode { endpoint: String, message: String },

    #[error("网络传输失败（端点：{endpoint}）：{message}")]
    Transport { endpoint: String, message: String },

    #[error("接口业务错误（code={code}，端点：{endpoint}）：{message}")]
    ApiError {
        endpoint: String,
        code: i64,
        message: String,
    },

    #[error(
        "水月雨官方社区暂不支持「手机号 + 密码」登录，请改用绑定的邮箱或用户名登录，或前往官方网页使用手机验证码登录"
    )]
    PhonePasswordUnsupported,

    #[error("账号认证参数 `{field}` 无效：{reason}")]
    InvalidAuthInput { field: &'static str, reason: String },

    #[error("无效的请求路径参数 `{param}`：{reason}")]
    InvalidPathSegment { param: &'static str, reason: String },

    #[error("端点 `{endpoint}` 需要登录鉴权令牌")]
    AuthRequired { endpoint: &'static str },

    #[error("并发刷新期间 refresh_token 已变更或会话已注销，已中止覆盖")]
    RefreshTokenChanged,

    #[error("频响曲线第 {line} 行解析失败：{reason}")]
    InvalidFrequencyResponse { line: usize, reason: String },

    #[error("社区 PEQ 未通过 MM3A 安全校验：{reason}")]
    InvalidCommunityPeq { reason: String },

    #[error("凭据存储后端不可用（{backend}）：{message}")]
    CredentialStoreUnavailable { backend: String, message: String },

    #[error("安全凭据存储操作失败（操作：{operation}）：{message}")]
    CredentialStore {
        operation: &'static str,
        message: String,
    },

    #[error("Schema `{schema}` 序列化失败：{message}")]
    SchemaSerialization {
        schema: &'static str,
        message: String,
    },
}

impl CommunityError {
    /// 是否属于可安全重试的临时性错误（超时、限流、5xx）。
    pub const fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::Timeout { .. } | Self::RateLimited { .. } | Self::ServerError { .. }
        )
    }

    /// 是否属于系统凭据库后端当前不可用（允许安全回退至隔离文件存储）。
    pub const fn is_credential_store_unavailable(&self) -> bool {
        matches!(self, Self::CredentialStoreUnavailable { .. })
    }
}
