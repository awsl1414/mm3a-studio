//! IPC 命令诊断追踪时钟与记录辅助（`dev-debug` 下采集耗时、 revision 与结构化错误码）。

#[cfg(feature = "dev-debug")]
use std::time::Instant;

use crate::error::CommandError;
use crate::state::{StudioSnapshotDto, StudioState};

#[cfg(feature = "dev-debug")]
fn error_code_label(err: &CommandError) -> String {
    serde_json::to_value(err.code)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{:?}", err.code))
}

#[cfg(feature = "dev-debug")]
pub(crate) fn trace_snapshot_command(
    state: &StudioState,
    name: &'static str,
    started: Instant,
    result: &Result<StudioSnapshotDto, CommandError>,
) {
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match result {
        Ok(snap) => state.record_dev_trace(
            "command",
            name,
            true,
            Some(duration_ms),
            Some(snap.revision),
            None,
            serde_json::json!({
                "connected": snap.connected,
                "track": snap.firmware_track,
                "transportMode": snap.transport_mode,
            }),
        ),
        Err(err) => state.record_dev_trace(
            "command",
            name,
            false,
            Some(duration_ms),
            None,
            Some(error_code_label(err)),
            serde_json::json!({
                "details": err.details,
            }),
        ),
    }
}

#[cfg(not(feature = "dev-debug"))]
#[derive(Clone, Copy)]
pub(crate) struct TraceClock;

#[cfg(not(feature = "dev-debug"))]
pub(crate) fn trace_snapshot_command(
    _state: &StudioState,
    _name: &'static str,
    _started: TraceClock,
    _result: &Result<StudioSnapshotDto, CommandError>,
) {
}

#[cfg(feature = "dev-debug")]
pub(crate) fn trace_generic_command<T>(
    state: &StudioState,
    name: &'static str,
    started: Instant,
    result: &Result<T, CommandError>,
    detail: serde_json::Value,
) {
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match result {
        Ok(_) => {
            state.record_dev_trace("command", name, true, Some(duration_ms), None, None, detail);
        }
        Err(err) => {
            state.record_dev_trace(
                "command",
                name,
                false,
                Some(duration_ms),
                None,
                Some(error_code_label(err)),
                serde_json::json!({
                    "context": detail,
                    "details": err.details,
                }),
            );
        }
    }
}

#[cfg(not(feature = "dev-debug"))]
pub(crate) fn trace_generic_command<T>(
    _state: &StudioState,
    _name: &'static str,
    _started: TraceClock,
    _result: &Result<T, CommandError>,
    _detail: serde_json::Value,
) {
}

#[cfg(feature = "dev-debug")]
pub(crate) type TraceClock = Instant;

#[cfg(feature = "dev-debug")]
pub(crate) fn trace_clock() -> TraceClock {
    Instant::now()
}

#[cfg(not(feature = "dev-debug"))]
pub(crate) const fn trace_clock() -> TraceClock {
    TraceClock
}
