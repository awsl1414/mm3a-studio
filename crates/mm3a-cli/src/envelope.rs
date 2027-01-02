//! 严格对齐 `api/cli-json/envelope.schema.json` 的顶层 JSON 输出信封。

use std::io::Write;

use serde::Serialize;
use serde_json::Value;

use crate::error::CliError;

/// `api/cli-json/envelope.schema.json` 固定的契约语义版本号。
pub const CLI_JSON_SCHEMA_VERSION: &str = "1.0.0";

/// 向 stdout 输出单行并在下游管道提前关闭（`BrokenPipe`）时静默返回，避免 `println!` 触发 101 Panic。
pub fn write_stdout_line(line: &str) {
    let mut stdout = std::io::stdout().lock();
    if let Err(err) = writeln!(stdout, "{line}")
        && err.kind() != std::io::ErrorKind::BrokenPipe
    {
        write_stderr_line(&format!("写入标准输出失败：{err}"));
    }
}

/// 向 stderr 输出单行并忽略 `BrokenPipe`，确保 CLI 在任意管道环境下零 Panic。
pub fn write_stderr_line(line: &str) {
    let mut stderr = std::io::stderr().lock();
    let _ = writeln!(stderr, "{line}");
}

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
    write_stdout_line(&serialized);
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
        write_stdout_line(&serialized);
    } else {
        write_stdout_line(&format!(
            "{{\"schemaVersion\":\"1.0.0\",\"ok\":false,\"command\":\"{command}\",\"error\":{{\"code\":\"INTERNAL_ERROR\",\"message\":\"错误信封序列化失败\",\"recoverable\":false}}}}"
        ));
    }
}
