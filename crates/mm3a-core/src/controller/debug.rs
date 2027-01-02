//! `Mm3aController` `v2-debug` 免拆机调试台 API。

use mm3a_protocol::constants::HID_REPORT_LEN;
use mm3a_protocol::{DebugAgentStatus, DebugCommand, DebugRingLog};

use super::Mm3aController;
use crate::commands;
use crate::debug_guard::{
    AcmI2cReadRequest, AcmI2cReadResult, AcmI2cWriteRequest, AcmI2cWriteResult, RamSnapshotRegion,
    RamSnapshotResult,
};
use crate::error::CoreError;

impl Mm3aController {
    /// 查询 `v2-debug` `HID 0x3E sub 0` 调试代理武装状态。
    pub async fn debug_agent_status(&self) -> Result<DebugAgentStatus, CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        commands::debug_agent_status_locked(&st, &caps, self.timing).await
    }

    /// 显式武装或解除 `v2-debug` `HID 0x3E sub 0` 调试代理。
    pub async fn debug_agent_arm(&self, armed: bool) -> Result<DebugAgentStatus, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        commands::debug_agent_arm_locked(&st, &caps, self.timing, armed).await
    }

    /// 读取 `v2-debug` `HID 0x3E sub 1` 5 字节诊断环形日志（未武装时返回错误）。
    pub async fn debug_agent_ring_log(&self) -> Result<DebugRingLog, CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        commands::debug_agent_ring_log_locked(&st, &caps, self.timing).await
    }

    /// 通过 `v2-debug` `HID 0x3E sub 2` 读取白名单 RAM 窗口（1..=16 B，未武装或非白名单地址拒绝）。
    pub async fn debug_agent_ram_peek(&self, addr: u32, len: u8) -> Result<Vec<u8>, CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        commands::debug_agent_ram_peek_locked(&st, &caps, self.timing, addr, len).await
    }

    /// 免拆机调试台受控 `ACM8625S` I2C 读取（要求 `v2-debug` 轨道，自动经 `HID 0x3E sub 0` 武装并通过地址/范围白名单护栏）。
    pub async fn debug_acm_i2c_read(
        &self,
        req: AcmI2cReadRequest,
    ) -> Result<AcmI2cReadResult, CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        commands::debug_acm_i2c_read_locked(&st, &caps, self.timing, req).await
    }

    /// 免拆机调试台受控 `ACM8625S` I2C 写入（要求 `v2-debug` 轨道，自动经 `HID 0x3E sub 0` 武装并通过分频/相位/DRC 安全护栏）。
    pub async fn debug_acm_i2c_write(
        &self,
        req: &AcmI2cWriteRequest,
    ) -> Result<AcmI2cWriteResult, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        commands::debug_acm_i2c_write_locked(&st, &caps, self.timing, req).await
    }

    /// 免拆机调试台只读白名单 RAM 诊断快照（要求 `v2-debug` 轨道；USB 下经 `HID 0x3E` 读取真实硬件 RAM 并附 `rawHex`）。
    pub async fn debug_ram_snapshot(
        &self,
        regions: &[RamSnapshotRegion],
    ) -> Result<RamSnapshotResult, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        commands::debug_ram_snapshot_locked(&mut st, &caps, self.timing, regions).await
    }

    /// 执行受安全门控的调试台 HID 命令（硬拒绝 `0x3A`、未确认 `0x05` 及绕过业务护栏的 `RawHid` 受控写入）。
    pub async fn execute_debug_hid(
        &self,
        cmd: &DebugCommand,
    ) -> Result<Option<[u8; HID_REPORT_LEN]>, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        commands::execute_debug_hid_locked(&mut st, &caps, self.timing, cmd).await
    }
}
