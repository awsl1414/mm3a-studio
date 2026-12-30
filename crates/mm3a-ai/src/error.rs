//! `mm3a-ai` 结构化错误定义。
//!
//! 所有错误变体均严禁携带明文 API Key 或敏感凭据。

use thiserror::Error;

/// AI 基座统一错误枚举。
#[derive(Debug, Error)]
pub enum AiError {
    #[error("AI 功能「{capability}」当前未启用")]
    Disabled { capability: &'static str },

    #[error("AI 配置字段 `{field}` 无效：{reason}")]
    InvalidConfig { field: &'static str, reason: String },

    #[error("服务商「{provider}」需要配置 API Key 后才能发起远端请求")]
    ApiKeyMissing { provider: String },

    #[error("AI 请求超时（阈值 {timeout_ms} ms）")]
    Timeout { timeout_ms: u64 },

    #[error("AI 网络传输失败：{message}")]
    Transport { message: String },

    #[error("AI 远端接口返回 HTTP {status}：{body_preview}")]
    HttpStatus { status: u16, body_preview: String },

    #[error("AI 响应内容解析失败：{message}")]
    ProtocolDecode { message: String },

    #[error("AI 输出未通过安全防火墙校验：{reason}")]
    GuardRejected { reason: String },

    #[error("当前构建未启用远端 AI HTTP 客户端（client feature）")]
    ClientFeatureDisabled,

    #[error("构建 AI HTTP 客户端失败：{message}")]
    ClientBuild { message: String },
}
