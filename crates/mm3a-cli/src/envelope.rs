//! 严格对齐 `api/cli-json/envelope.schema.json` 的顶层 JSON 输出信封。

use serde::Serialize;
use serde_json::Value;

use crate::error::CliError;

/// `api/cli-json/envelope.schema.json` 固定的契约语义版本号。
pub const CLI_JSON_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuccessEnvelope<'a> {
    pub schema_version: &'static str,
    pub ok: bool,
    pub command: &'a str,
    pub data: Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorEnvelope<'a> {
    pub schema_version: &'static str,
    pub ok: bool,
    pub command: &'a str,
    pub error: &'a CliError,
}

/// 将任意可序列化负载打印为合规的成功信封到 stdout（要求顶层负载为 JSON 对象）。
pub fn print_json_ok(command: &str, data: Value) -> Result<(), CliError> {
    let payload = if data.is_object() {
        data
    } else {
        serde_json::json!({ "value": data })
    };
    let env = SuccessEnvelope {
        schema_version: CLI_JSON_SCHEMA_VERSION,
        ok: true,
        command,
        data: payload,
    };
    let serialized = serde_json::to_string_pretty(&env)
        .map_err(|err| CliError::internal_error(format!("JSON 信封序列化失败：{err}")))?;
    println!("{serialized}");
    Ok(())
}

/// 将结构化错误打印为合规的失败信封到 stdout，便于脚本通过 `jq` 稳定解析。
pub fn print_json_err(command: &str, err: &CliError) {
    let env = ErrorEnvelope {
        schema_version: CLI_JSON_SCHEMA_VERSION,
        ok: false,
        command,
        error: err,
    };
    if let Ok(serialized) = serde_json::to_string_pretty(&env) {
        println!("{serialized}");
    } else {
        println!(
            "{{\"schemaVersion\":\"1.0.0\",\"ok\":false,\"command\":\"{command}\",\"error\":{{\"code\":\"INTERNAL_ERROR\",\"message\":\"错误信封序列化失败\",\"recoverable\":false}}}}"
        );
    }
}
