//! `StudioState` 薄门面重导出层：保持全仓既有 `crate::state::*` 引用 100% 兼容，
//! 实际实现已分层解耦至 `snapshot/{mod,model,validators}.rs` 与 `services/*`。

pub use crate::services::StorageMaintenanceState;
#[cfg(all(desktop, test))]
pub(crate) use crate::services::backend_router::{
    require_daemon_rpc_bool, require_daemon_rpc_u8, require_daemon_rpc_u16,
};
#[cfg(all(unix, desktop, test))]
pub use crate::services::run_daemon_event_loop;
#[cfg(desktop)]
pub use crate::services::{PollTransportState, run_host_connection_loop};
#[cfg(all(desktop, any(debug_assertions, feature = "dev-debug")))]
pub(crate) use crate::snapshot::normalize_non_empty_env;
pub use crate::snapshot::{
    OtaStatusDto, SnapshotNotifier, StudioSnapshotDto, StudioState, VisualPreferencesDto,
};
#[cfg(test)]
pub use crate::snapshot::{default_peq_bands, volume_step_to_db};
