//! 宿主单元与端到端集成测试，按业务域拆分为独立小文件并复用 `harness` 与 `fixtures`。

mod ai;
mod automation;
mod community;
mod community_social;
mod connection_ux_regressions;
mod contract;
mod debug;
mod device;
mod device_ble;
mod device_daemon;
mod errors;
mod fixtures;
mod harness;
// 24 格矩阵与回滚回归依赖 Unix Domain Socket 守护进程回环，仅在 Unix 目标编译运行。
#[cfg(unix)]
mod matrix_24_seam;
mod official_firmware;
#[cfg(desktop)]
mod os_audio_sync;
mod ota;
mod ota_guard_blackbox;
mod peq;
mod power_and_prefs;
mod storage;
mod updater;
