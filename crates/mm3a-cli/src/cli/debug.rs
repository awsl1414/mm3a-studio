//! `device debug` 子命令实现：`v2-debug` 受控免拆机诊断代理与 `ACM8625S` I2C 护栏访问。

use mm3a_core::{AcmI2cReadRequest, AcmI2cWriteRequest, RamSnapshotRegion};
use serde_json::Value;

use super::args::DeviceDebugCommands;
use super::output::parse_hex_bytes;
use crate::backend::DeviceBackend;
use crate::error::CliError;

pub async fn run_device_debug_command(
    dev: &mut dyn DeviceBackend,
    action: &DeviceDebugCommands,
) -> Result<(Value, String), CliError> {
    match action {
        DeviceDebugCommands::Status => {
            let val = dev.debug_agent_status().await?;
            let text = format!(
                "HID 0x3E 调试代理：armed={} ring_head={}",
                val["armed"], val["ringHead"]
            );
            Ok((val, text))
        }
        DeviceDebugCommands::Arm { state } => {
            let val = dev.debug_agent_arm(state.as_bool()).await?;
            let text = format!("已更新 HID 0x3E 调试代理武装状态：armed={}", val["armed"]);
            Ok((val, text))
        }
        DeviceDebugCommands::RingLog => {
            let val = dev.debug_ring_log().await?;
            let text = format!(
                "HID 0x3E 环形日志：head={} entries={}",
                val["head"], val["entriesHex"]
            );
            Ok((val, text))
        }
        DeviceDebugCommands::RamPeek { addr, len } => {
            let val = dev.debug_ram_peek(*addr, *len).await?;
            let text = format!(
                "RAM Peek 0x{addr:08X} ({len} B)：{}",
                val["rawHex"].as_str().unwrap_or_default()
            );
            Ok((val, text))
        }
        DeviceDebugCommands::RamSnapshot { regions } => {
            let mapped: Vec<RamSnapshotRegion> = regions
                .iter()
                .copied()
                .map(RamSnapshotRegion::from)
                .collect();
            let val = dev.debug_ram_snapshot(&mapped).await?;
            let count = val["regions"].as_array().map_or(0, Vec::len);
            let text = format!("已采集 {count} 个只读白名单 RAM 诊断区域快照");
            Ok((val, text))
        }
        DeviceDebugCommands::AcmRead {
            chip,
            page,
            reg,
            len,
        } => {
            let val = dev
                .debug_acm_i2c_read(AcmI2cReadRequest {
                    chip_addr: *chip,
                    page: *page,
                    reg: *reg,
                    len: *len,
                })
                .await?;
            let text = format!("ACM8625S 0x{chip:02X} P{page:02X}:0x{reg:02X} ({len} B) 读取成功");
            Ok((val, text))
        }
        DeviceDebugCommands::AcmWrite {
            chip,
            page,
            reg,
            data,
            acknowledge_crossover_guard,
        } => {
            let bytes = parse_hex_bytes(data)?;
            let val = dev
                .debug_acm_i2c_write(&AcmI2cWriteRequest {
                    chip_addr: *chip,
                    page: *page,
                    reg: *reg,
                    data: bytes,
                    acknowledge_crossover_guard: *acknowledge_crossover_guard,
                })
                .await?;
            let text = format!(
                "ACM8625S 0x{chip:02X} P{page:02X}:0x{reg:02X} 写入成功（{} B）",
                val["bytesWritten"]
            );
            Ok((val, text))
        }
    }
}
