//! MOONDROP MM3A 命令行工具（对齐 `api/cli-json/` 与 `api/daemon-rpc/` 契约）。

mod backend;
mod cli;
mod community_cmd;
mod envelope;
mod error;

use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    cli::run().await
}
