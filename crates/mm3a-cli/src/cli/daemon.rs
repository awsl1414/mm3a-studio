//! `daemon` 子命令实现：本地单拥有者守护进程连通性、健康与运行时状态诊断。

use std::path::PathBuf;

use serde_json::Value;

use super::args::DaemonCommands;
use crate::backend::{DaemonRpcBackend, resolve_daemon_endpoint};
use crate::error::CliError;

pub async fn run_daemon_command(
    daemon_endpoint: Option<PathBuf>,
    action: &DaemonCommands,
) -> Result<(Value, String), CliError> {
    let endpoint = resolve_daemon_endpoint(daemon_endpoint);
    let client = DaemonRpcBackend::new(endpoint);
    match action {
        DaemonCommands::Ping => {
            let val = client.ping().await?;
            let text = format!("守护进程响应正常：{val}");
            Ok((val, text))
        }
        DaemonCommands::Health => {
            let val = client.health().await?;
            let text = format!("守护进程健康：{val}");
            Ok((val, text))
        }
        DaemonCommands::Status => {
            let val = client.daemon_status().await?;
            let text = format!("守护进程状态：{val}");
            Ok((val, text))
        }
    }
}
