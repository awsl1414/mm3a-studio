//! 宿主单元与端到端集成测试，按业务域拆分为独立小文件并复用 `harness` 与 `fixtures`。

mod ai;
mod automation;
mod community;
mod community_social;
mod contract;
mod debug;
mod device;
mod device_ble;
mod device_daemon;
mod errors;
mod fixtures;
mod harness;
mod matrix_24_seam;
mod official_firmware;
mod ota;
mod peq;
mod power_and_prefs;
mod storage;
mod updater;
