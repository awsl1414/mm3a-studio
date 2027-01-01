//! 后端自动解析与统一工厂（`auto` / `direct` / `daemon` / `mock`）。

use std::path::PathBuf;

use mm3a_daemon::default_daemon_endpoint;

#[cfg(feature = "mock")]
use super::mock::MockBackend;
use super::{BackendMode, DaemonRpcBackend, DeviceBackend, DirectBackend, MockTrackArg};
use crate::error::CliError;

/// 返回平台默认的本地单拥有者守护进程端点路径。
pub fn resolve_daemon_endpoint(override_path: Option<PathBuf>) -> PathBuf {
    override_path.unwrap_or_else(default_daemon_endpoint)
}

/// 根据 `--backend` 与可选参数异步实例化对应后端；`auto` 仅探测运行中的守护进程或回退直连，严禁静默回落 Mock。
// 禁用 `mock` feature 时 `BackendMode::Mock` 分支返回 `Err(UnsupportedCapability)`。
#[allow(clippy::unnecessary_wraps)]
pub async fn create_backend(
    mode: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
) -> Result<Box<dyn DeviceBackend>, CliError> {
    let endpoint = resolve_daemon_endpoint(daemon_endpoint);
    match mode {
        BackendMode::Direct => Ok(Box::new(DirectBackend::connect_native().await?)),
        BackendMode::Daemon => Ok(Box::new(DaemonRpcBackend::new(endpoint))),
        BackendMode::Mock => {
            #[cfg(feature = "mock")]
            {
                Ok(Box::new(MockBackend::new(mock_track.into())))
            }
            #[cfg(not(feature = "mock"))]
            {
                let _ = mock_track;
                Err(CliError::unsupported_capability(
                    "当前 mm3a-cli 未启用 `mock` 编译特性",
                    None,
                ))
            }
        }
        BackendMode::Auto => {
            let daemon = DaemonRpcBackend::new(endpoint);
            if daemon.ping().await.is_ok() {
                Ok(Box::new(daemon))
            } else {
                Ok(Box::new(DirectBackend::connect_native().await?))
            }
        }
    }
}
