//! CLI 输出信封派发、退出码映射与通用参数解析辅助函数。

use std::ffi::OsStr;
use std::process::ExitCode;

use serde_json::{Value, json};

use super::args::parse_hex_or_dec_u8;
use crate::envelope::{print_json_err, print_json_ok, write_stderr_line, write_stdout_line};
use crate::error::CliError;

/// 判断命令行参数列表中是否包含有效的 `--json` 全局标志：
/// 遇 `--` 位置参数分隔符即停止扫描，并跳过已知带值选项的紧随参数值，避免误将搜索词或参数值判为 `--json`。
pub fn args_request_json<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        if s == "--" {
            break;
        }
        if s == "--json" {
            return true;
        }
        if matches!(
            s.to_str(),
            Some(
                "--query"
                    | "--daemon-endpoint"
                    | "--endpoint"
                    | "--socket"
                    | "--input"
                    | "--output"
                    | "--account"
                    | "--password-env"
                    | "--rgb"
                    | "--backend"
                    | "--mock-track"
                    | "--region"
                    | "--target"
            )
        ) {
            let _ = iter.next();
        }
    }
    false
}

pub fn raw_args_request_json() -> bool {
    args_request_json(std::env::args_os().skip(1))
}

pub fn handle_parse_error(err: &clap::Error) -> ExitCode {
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
    CliError::invalid_args("", None).exit_code()
}

pub fn emit_command_result(
    cmd: &str,
    json_mode: bool,
    result: Result<(Value, String), CliError>,
) -> ExitCode {
    match result {
        Ok((data, text)) => {
            if json_mode {
                if let Err(err) = print_json_ok(cmd, data) {
                    print_json_err(cmd, &err);
                    return err.exit_code();
                }
            } else {
                write_stdout_line(&text);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            if json_mode {
                print_json_err(cmd, &err);
            } else {
                write_stderr_line(&format!("错误 [{}]：{}", err.code.as_str(), err.message));
            }
            err.exit_code()
        }
    }
}

pub fn parse_rgb(raw: &str) -> Result<[u8; 3], CliError> {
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

pub fn parse_hex_bytes(raw: &str) -> Result<Vec<u8>, CliError> {
    let cleaned: String = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))
        .unwrap_or(raw.trim())
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-')
        .collect();
    if !cleaned.is_ascii() {
        return Err(CliError::invalid_args(
            "十六进制字符串仅允许 ASCII 字符（0-9、a-f、A-F）",
            None,
        ));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::CliErrorCode;

    #[test]
    fn parse_hex_bytes_rejects_non_ascii_without_panicking() {
        for bad in ["中文", "aéa", "€€"] {
            let err = parse_hex_bytes(bad).unwrap_err();
            assert_eq!(err.code, CliErrorCode::InvalidArgs);
        }
        assert_eq!(
            parse_hex_bytes("0xDE:AD-BE ef").unwrap(),
            vec![0xDE, 0xAD, 0xBE, 0xEF]
        );
    }

    #[test]
    fn args_request_json_ignores_flag_values_and_double_dash_tail() {
        assert!(args_request_json(["--json", "device", "status"]));
        assert!(args_request_json(["device", "status", "--json"]));
        assert!(!args_request_json([
            "community",
            "list",
            "--query",
            "--json"
        ]));
        assert!(!args_request_json(["device", "status", "--", "--json"]));
        assert!(!args_request_json([
            "peq",
            "import-apo",
            "--input",
            "--json"
        ]));
    }
}
