//! 应用用例编排服务层：将原 `state.rs` 拆分为路由、设备控制、OTA、偏好落盘、发现循环与存储异步门面。

pub mod backend_router;
pub mod device;
pub mod discovery_loop;
pub mod discovery_signal;
pub mod mobile_discovery;
pub mod official_firmware;
pub mod ota_service;
pub mod preferences_service;
pub mod storage_service;
pub mod vu_poller;

#[cfg(all(unix, desktop, test))]
pub use discovery_loop::run_daemon_event_loop;
#[cfg(desktop)]
pub use discovery_loop::{PollTransportState, run_host_connection_loop};
pub use storage_service::StorageMaintenanceState;
