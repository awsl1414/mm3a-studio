//! 免拆机调试台受控 `ACM8625S` I2C 安全护栏与只读白名单 RAM 快照模型。
//!
//! 物理安全不变量（对齐 `docs/HARDWARE_PROTOCOL_SPEC.md` 与 `docs/research/reports/05-firmware-audio-dsp-acm8625s-re.md`）：
//! 1. 仅允许访问双数字功放 8 位写地址 `0x58`（主/右箱）与 `0x5C`（副/左箱）；
//! 2. 永久封锁 `2.5 kHz` 四阶主动分频 Biquad 系数区（`Page 0x06: 0xB0..0xFF`、`Page 0x07`、`Page 0x08`、`Page 0x09: 0x00..0x13`）与写入锁存（`Page 0x01: 0x02`）；
//! 3. `Page 0x04: 0x20..0x2F` 输入混音器严禁局部写入或单独反相 Ch1（高音）/ Ch2（低音），必须整块 16 B 写入且严格保持 Ch1 非反相、Ch2 180° 相对反相（`c_ch2 == -c_ch1`）及上限 `<= +3.0 dB`；
//! 4. `Page 0x04: 0x7C..0x83` 声道数字音量平衡仅允许整块 8 B 同步写入且严禁正增益（`<= 0x0080_0000`）；
//! 5. 永久封锁末级热保护与振幅保护 DRC/AGL 参数区（`Page 0x04: 0x8C..0xFF`、`Page 0x05: 0x04..0xFF`、`Page 0x06: 0x04..0x6F`、`Page 0x09: 0x78..Page 0x0A: 0x77`、`Page 0x0C: 0xD4..Page 0x0E: 0x27`）及模拟功放解锁/超限增益寄存器。

use mm3a_protocol::FirmwareTrack;
pub use mm3a_protocol::constants::{
    ACM8625S_ADDR_MASTER_RIGHT, ACM8625S_ADDR_SLAVE_LEFT, ACM8625S_MAX_IO_LEN, ACM8625S_MAX_PAGE,
    HID_DEBUG_SUBOP_ACM_I2C_READ, HID_DEBUG_SUBOP_ACM_I2C_WRITE,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::CoreError;

/// 控制与电源/模拟增益页。
pub const ACM8625S_PAGE_CTRL: u8 = 0x00;
/// Biquad 系数 RAM 写锁存页。
pub const ACM8625S_PAGE_LATCH: u8 = 0x01;
/// 输入混音器、数字通道平衡与前级 DRC 页。
pub const ACM8625S_PAGE_MIXER: u8 = 0x04;
/// 3 段保护 DRC 阈值与压限参数页（含 `0x4C`/`0x74`/`0x9C`）。
pub const ACM8625S_PAGE_DRC: u8 = 0x05;
/// Ch1 高音分频与 DRC 页（`0xB0..=0xFF` 为分频系数）。
pub const ACM8625S_PAGE_BQ_START: u8 = 0x06;
/// Ch1/Ch2 分频 Biquad 页。
pub const ACM8625S_PAGE_BQ_MID_A: u8 = 0x07;
/// Ch2 低音分频 Biquad 页。
pub const ACM8625S_PAGE_BQ_MID_B: u8 = 0x08;
/// Ch2 低音分频尾部（`0x00..=0x13`）与 DRC 分频滤波页（`0x78..=0xFF`）。
pub const ACM8625S_PAGE_BQ_END: u8 = 0x09;
/// DRC 分频滤波页尾部（`0x00..=0x77`）。
pub const ACM8625S_PAGE_DRC_SPLIT_END: u8 = 0x0A;
/// 后级 DRC/AGL 保护起始页（`0xD4..=0xFF`）。
pub const ACM8625S_PAGE_DRC_TAIL_START: u8 = 0x0C;
/// 后级 DRC/AGL 保护中页。
pub const ACM8625S_PAGE_DRC_TAIL_MID: u8 = 0x0D;
/// 后级 DRC/AGL 保护结束页（`0x00..=0x27`）。
pub const ACM8625S_PAGE_DRC_TAIL_END: u8 = 0x0E;

/// `Page 0x00` 模拟功放增益寄存器（出厂上限 `0xCF`）。
pub const ACM8625S_REG_ANALOG_GAIN_CH1: u8 = 0x0F;
pub const ACM8625S_REG_ANALOG_GAIN_CH2: u8 = 0x10;
pub const ACM8625S_STOCK_ANALOG_GAIN_MAX: u8 = 0xCF;
/// `Page 0x00` 解锁/软复位密钥区（`0xFC..=0xFE`）。
pub const ACM8625S_REG_UNLOCK_START: u8 = 0xFC;
pub const ACM8625S_REG_UNLOCK_END: u8 = 0xFE;

/// `Page 0x01` Biquad 系数锁存寄存器。
pub const ACM8625S_REG_BQ_LATCH: u8 = 0x02;

/// `Page 0x04` 2×2 输入混音器寄存器范围（Ch1 `0x20..=0x27`，Ch2 `0x28..=0x2F`）。
pub const ACM8625S_REG_MIXER_START: u8 = 0x20;
pub const ACM8625S_REG_MIXER_END: u8 = 0x2F;
pub const ACM8625S_MIXER_FULL_LEN: usize = 16;
/// `1.2.5` 实测输入混音器最大安全增益系数（`+3.00 dB`, Q9.23 `0x00B4CE08`）。
pub const ACM8625S_MIXER_MAX_COEFF_Q923: i32 = 0x00B4_CE08;

/// `Page 0x04` 声道数字音量平衡寄存器范围（Ch1 `0x7C..=0x7F`，Ch2 `0x80..=0x83`）。
pub const ACM8625S_REG_BALANCE_START: u8 = 0x7C;
pub const ACM8625S_REG_BALANCE_END: u8 = 0x83;
pub const ACM8625S_BALANCE_FULL_LEN: usize = 8;
/// `0.00 dB` Q9.23 数字满量程上限（严禁正增益）。
pub const ACM8625S_UNITY_GAIN_Q923: i32 = 0x0080_0000;

/// `Page 0x04` 前级 DRC/AGL 起始寄存器。
pub const ACM8625S_REG_P04_DRC_START: u8 = 0x8C;
/// `Page 0x05` 3 段保护 DRC 阈值代表寄存器（Low `-19.50` / Mid `-13.50` / High `-16.50 dBFS`）。
pub const ACM8625S_DRC_THRESHOLD_REGS: [u8; 3] = [0x4C, 0x74, 0x9C];
pub const ACM8625S_REG_P05_DRC_START: u8 = 0x04;
/// `Page 0x06` 保护 DRC 区间与分频 Biquad 起始偏移。
pub const ACM8625S_REG_P06_DRC_START: u8 = 0x04;
pub const ACM8625S_REG_P06_DRC_END: u8 = 0x6F;
pub const ACM8625S_REG_P06_BQ_START: u8 = 0xB0;
/// `Page 0x09` 分频 Biquad 结束偏移与 DRC 分频起始偏移。
pub const ACM8625S_REG_P09_BQ_END: u8 = 0x13;
pub const ACM8625S_REG_P09_DRC_SPLIT_START: u8 = 0x78;
/// `Page 0x0A` DRC 分频结束偏移。
pub const ACM8625S_REG_P0A_DRC_SPLIT_END: u8 = 0x77;
/// `Page 0x0C` / `Page 0x0E` 尾部保护 DRC 偏移边界。
pub const ACM8625S_REG_P0C_DRC_START: u8 = 0xD4;
pub const ACM8625S_REG_P0E_DRC_END: u8 = 0x27;

/// 受控 `ACM8625S` I2C 读取请求。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AcmI2cReadRequest {
    pub chip_addr: u8,
    pub page: u8,
    pub reg: u8,
    pub len: u8,
}

/// 受控 `ACM8625S` I2C 写入请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AcmI2cWriteRequest {
    pub chip_addr: u8,
    pub page: u8,
    pub reg: u8,
    pub data: Vec<u8>,
    pub acknowledge_crossover_guard: bool,
}

/// 受控 `ACM8625S` I2C 读取响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AcmI2cReadResult {
    pub chip_addr: u8,
    pub page: u8,
    pub reg: u8,
    pub data: Vec<u8>,
}

/// 受控 `ACM8625S` I2C 写入审计结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AcmI2cWriteResult {
    pub chip_addr: u8,
    pub page: u8,
    pub reg: u8,
    pub bytes_written: usize,
    pub audited: bool,
}

/// 只读白名单 RAM 诊断快照区域（与 `api/daemon-rpc/rpc.schema.json` 一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RamSnapshotRegion {
    V2CfgRam,
    SysState,
    VuMeters,
    BtTelemetry,
    RingLog,
}

impl RamSnapshotRegion {
    /// 全部受白名单允许的只读诊断区域（按固定顺序）。
    pub const ALL: [Self; 5] = [
        Self::V2CfgRam,
        Self::SysState,
        Self::VuMeters,
        Self::BtTelemetry,
        Self::RingLog,
    ];

    /// 返回该诊断区在 BT8961B 地址空间的真实只读基址与长度（严格对齐 `module_debug.S` 白名单窗口）。
    pub const fn memory_window(self) -> (u32, usize) {
        match self {
            Self::V2CfgRam => (0x0002_BBE0, 16),
            Self::SysState => (0x0004_E4EC, 128),
            Self::VuMeters => (0x0001_4366, 8),
            Self::BtTelemetry => (0x0004_1770, 16),
            Self::RingLog => (0x0002_BBFA, 6),
        }
    }
}

/// 单个只读白名单 RAM 区域快照条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RamSnapshotEntry {
    pub region: RamSnapshotRegion,
    pub base_addr: u32,
    pub size_bytes: usize,
    pub summary: Value,
    /// USB `HID 0x3E` 直接从硬件读取到的十六进制原始 RAM / 环形日志字节（纯 BLE 拓扑为 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_hex: Option<String>,
}

/// `debug_ram_snapshot` 诊断输出结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RamSnapshotResult {
    pub track: FirmwareTrack,
    pub regions: Vec<RamSnapshotEntry>,
}

/// 校验 I2C 8 位写地址是否为合法的双 `ACM8625S` 芯片地址（`0x58` 主右箱或 `0x5C` 副左箱）。
pub const fn is_allowed_acm_addr(addr: u8) -> bool {
    matches!(addr, ACM8625S_ADDR_MASTER_RIGHT | ACM8625S_ADDR_SLAVE_LEFT)
}

/// 校验只读 `ACM8625S` I2C 诊断参数白名单（地址、页号、长度与寄存器不溢出）。
pub fn validate_acm_i2c_read(addr: u8, page: u8, reg: u8, len: usize) -> Result<(), CoreError> {
    if !is_allowed_acm_addr(addr) {
        return Err(CoreError::debug_guard_violation(format!(
            "非法 ACM8625S I2C 地址 0x{addr:02X}：仅允许 0x{ACM8625S_ADDR_MASTER_RIGHT:02X}（主右箱）或 0x{ACM8625S_ADDR_SLAVE_LEFT:02X}（副左箱）"
        )));
    }
    if page > ACM8625S_MAX_PAGE {
        return Err(CoreError::debug_guard_violation(format!(
            "ACM8625S 页号 0x{page:02X} 越界（允许 0x00..=0x{ACM8625S_MAX_PAGE:02X}）"
        )));
    }
    if len == 0 || len > ACM8625S_MAX_IO_LEN {
        return Err(CoreError::debug_guard_violation(format!(
            "ACM8625S I2C 读取长度 {len} 非法（允许 1..={ACM8625S_MAX_IO_LEN} 字节）"
        )));
    }
    if usize::from(reg) + len > 256 {
        return Err(CoreError::debug_guard_violation(format!(
            "ACM8625S 寄存器范围 0x{reg:02X} + {len} 越出单页 256 字节边界"
        )));
    }
    Ok(())
}

/// 校验受控 `ACM8625S` I2C 写入请求是否遵守主动二分频、相位反相与 DRC 保护红线。
#[allow(clippy::too_many_lines)]
pub fn validate_acm_i2c_write(addr: u8, page: u8, reg: u8, value: &[u8]) -> Result<(), CoreError> {
    validate_acm_i2c_read(addr, page, reg, value.len())?;

    // 0. 永久封锁所有页的全局页切换寄存器 reg == 0x00（W7 P0-1）：
    // 防止主机在单次多字节 I2C 写事务中借 [target_page, v1, v2] 切入受保护页绕过跨页护栏。
    if reg == 0x00 {
        return Err(CoreError::debug_guard_violation(format!(
            "禁止写入 ACM8625S 全局页切换寄存器 Page 0x{page:02X}:0x00，防止单次写事务跨页切入受保护区绕过护栏"
        )));
    }

    let start = usize::from(reg);
    let end_exclusive = start + value.len();

    // 1. 永久保护 2.5 kHz 四阶主动分频 Biquad 系数区、末级 DRC 保护页（整页封锁 Page 0x05..=0x09，
    // 与固件 C10 硬安全护栏 100% 对齐）与写入锁存（Page 0x01:0x02）。
    if (ACM8625S_PAGE_DRC..=ACM8625S_PAGE_BQ_END).contains(&page) {
        return Err(CoreError::debug_guard_violation(format!(
            "禁止写入 ACM8625S 保护页 Page 0x{page:02X}:0x{reg:02X}（固件 C10 整页封锁 Page 0x05..=0x09，以保护 2.5 kHz 主动分频 Biquad 与末级 DRC）"
        )));
    }

    if page == ACM8625S_PAGE_LATCH
        && range_overlaps(
            start,
            end_exclusive,
            usize::from(ACM8625S_REG_BQ_LATCH),
            usize::from(ACM8625S_REG_BQ_LATCH) + 1,
        )
    {
        return Err(CoreError::debug_guard_violation(
            "禁止写入 Page 0x01:0x02 Biquad RAM 写锁存寄存器，防止破坏 2.5 kHz 主动分频系数",
        ));
    }

    // 2. 永久保护其余页的末级热/振幅保护 DRC、AGL 与 DRC 分频滤波器区。
    if (page == ACM8625S_PAGE_MIXER && end_exclusive > usize::from(ACM8625S_REG_P04_DRC_START))
        || (page == ACM8625S_PAGE_DRC_SPLIT_END
            && start <= usize::from(ACM8625S_REG_P0A_DRC_SPLIT_END))
        || (page == ACM8625S_PAGE_DRC_TAIL_START
            && end_exclusive > usize::from(ACM8625S_REG_P0C_DRC_START))
        || page == ACM8625S_PAGE_DRC_TAIL_MID
        || (page == ACM8625S_PAGE_DRC_TAIL_END && start <= usize::from(ACM8625S_REG_P0E_DRC_END))
    {
        return Err(CoreError::debug_guard_violation(format!(
            "禁止修改末级保护 DRC/AGL 参数区（Page 0x{page:02X}:0x{reg:02X}），严禁抬高出厂热保护与振幅保护阈值"
        )));
    }

    // 3. Page 0x00 模拟功放增益上限与解锁密钥保护。
    if page == ACM8625S_PAGE_CTRL {
        if range_overlaps(
            start,
            end_exclusive,
            usize::from(ACM8625S_REG_UNLOCK_START),
            usize::from(ACM8625S_REG_UNLOCK_END) + 1,
        ) {
            return Err(CoreError::debug_guard_violation(
                "禁止经调试台写入 Page 0x00:0xFC..0xFE 芯片解锁/软复位密钥区",
            ));
        }
        for (offset, &byte) in value.iter().enumerate() {
            let cur_reg = start + offset;
            if (cur_reg == usize::from(ACM8625S_REG_ANALOG_GAIN_CH1)
                || cur_reg == usize::from(ACM8625S_REG_ANALOG_GAIN_CH2))
                && byte > ACM8625S_STOCK_ANALOG_GAIN_MAX
            {
                return Err(CoreError::debug_guard_violation(format!(
                    "禁止将 Page 0x00:0x{cur_reg:02X} 模拟功放增益设为 0x{byte:02X}（超过出厂上限 0x{ACM8625S_STOCK_ANALOG_GAIN_MAX:02X}）"
                )));
            }
        }
    }

    // 4. Page 0x04: 0x20..0x2F 2×2 输入混音器相位保护红线：
    // 禁止局部写入 Ch1 或 Ch2，禁止单独反相 Ch1（高音）或取消 Ch2（低音）180° 相对反相。
    if page == ACM8625S_PAGE_MIXER
        && range_overlaps(
            start,
            end_exclusive,
            usize::from(ACM8625S_REG_MIXER_START),
            usize::from(ACM8625S_REG_MIXER_END) + 1,
        )
    {
        if reg != ACM8625S_REG_MIXER_START || value.len() != ACM8625S_MIXER_FULL_LEN {
            return Err(CoreError::debug_guard_violation(
                "Page 0x04:0x20..0x2F 输入混音器禁止局部写入，必须一次性原子写入完整 16 字节以防 Ch1/Ch2 单路反相",
            ));
        }
        let ch1_l = i32::from_be_bytes([value[0], value[1], value[2], value[3]]);
        let ch1_r = i32::from_be_bytes([value[4], value[5], value[6], value[7]]);
        let ch2_l = i32::from_be_bytes([value[8], value[9], value[10], value[11]]);
        let ch2_r = i32::from_be_bytes([value[12], value[13], value[14], value[15]]);

        if ch1_l < 0 || ch1_r < 0 {
            return Err(CoreError::debug_guard_violation(
                "分频相位红线拦截：严禁反相 Ch1 高音通道（Page 0x04:0x20..0x27 系数必须 >= 0）",
            ));
        }
        if ch2_l > 0 || ch2_r > 0 {
            return Err(CoreError::debug_guard_violation(
                "分频相位红线拦截：严禁取消 Ch2 低音通道 180° 相对反相（Page 0x04:0x28..0x2F 系数必须 <= 0）",
            ));
        }
        if ch1_l > ACM8625S_MIXER_MAX_COEFF_Q923 || ch1_r > ACM8625S_MIXER_MAX_COEFF_Q923 {
            return Err(CoreError::debug_guard_violation(
                "输入混音器增益超过 1.2.5 出厂安全上限（+3.00 dB / 0x00B4CE08）",
            ));
        }
        // Ch2 低音必须与 Ch1 高音保持精确相反数（相同通道路由 + 精确 180° 反相）。
        if ch1_l.checked_neg() != Some(ch2_l) || ch1_r.checked_neg() != Some(ch2_r) {
            return Err(CoreError::debug_guard_violation(
                "分频相位红线拦截：Ch2 低音混音系数必须与 Ch1 高音保持对称反相（ch2 == -ch1）",
            ));
        }
    }

    // 5. Page 0x04: 0x7C..0x83 通道数字平衡仅允许整块 8 B 同步衰减（Ch1 == Ch2 <= 0 dB）。
    if page == ACM8625S_PAGE_MIXER
        && range_overlaps(
            start,
            end_exclusive,
            usize::from(ACM8625S_REG_BALANCE_START),
            usize::from(ACM8625S_REG_BALANCE_END) + 1,
        )
    {
        if reg != ACM8625S_REG_BALANCE_START || value.len() != ACM8625S_BALANCE_FULL_LEN {
            return Err(CoreError::debug_guard_violation(
                "Page 0x04:0x7C..0x83 通道数字音量必须 8 字节同步写入 Ch1（高音）与 Ch2（低音）",
            ));
        }
        let ch1_vol = i32::from_be_bytes([value[0], value[1], value[2], value[3]]);
        let ch2_vol = i32::from_be_bytes([value[4], value[5], value[6], value[7]]);
        if ch1_vol < 0 || ch2_vol < 0 || ch1_vol != ch2_vol {
            return Err(CoreError::debug_guard_violation(
                "Page 0x04:0x7C..0x83 禁止非对称或负值写入 Ch1/Ch2 音量（必须保持高/低音分频平衡一致）",
            ));
        }
        if ch1_vol > ACM8625S_UNITY_GAIN_Q923 {
            return Err(CoreError::debug_guard_violation(
                "Page 0x04:0x7C..0x83 仅允许 <= 0.00 dB 衰减（Q9.23 <= 0x00800000），严禁正增益",
            ));
        }
    }

    Ok(())
}

/// 校验完整的受控 `ACM8625S` I2C 写入请求结构体（强制要求 `acknowledge_crossover_guard == true`）。
pub fn validate_acm_i2c_write_request(req: &AcmI2cWriteRequest) -> Result<(), CoreError> {
    if !req.acknowledge_crossover_guard {
        return Err(CoreError::debug_guard_violation(
            "执行受控 ACM8625S I2C 写入前必须显式设置 acknowledge_crossover_guard=true",
        ));
    }
    validate_acm_i2c_write(req.chip_addr, req.page, req.reg, &req.data)
}

/// 校验并规范化只读白名单 RAM 快照区域集合（空集合默认展开为全部 5 个只读区域）。
pub fn normalize_ram_snapshot_regions(regions: &[RamSnapshotRegion]) -> Vec<RamSnapshotRegion> {
    if regions.is_empty() {
        return RamSnapshotRegion::ALL.to_vec();
    }
    let mut out = Vec::with_capacity(regions.len());
    for &region in regions {
        if !out.contains(&region) {
            out.push(region);
        }
    }
    out
}

const fn range_overlaps(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    a_start < b_end && b_start < a_end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_only_master_0x58_and_slave_0x5c_addresses() {
        assert!(is_allowed_acm_addr(ACM8625S_ADDR_MASTER_RIGHT));
        assert!(is_allowed_acm_addr(ACM8625S_ADDR_SLAVE_LEFT));
        assert!(!is_allowed_acm_addr(0x5A));
        assert!(!is_allowed_acm_addr(0x00));

        assert!(validate_acm_i2c_read(0x58, 0x04, 0x20, 16).is_ok());
        assert!(validate_acm_i2c_read(0x5C, 0x00, 0x04, 1).is_ok());
        assert!(
            validate_acm_i2c_read(0x5A, 0x04, 0x20, 4)
                .unwrap_err()
                .is_debug_guard_violation()
        );
        assert!(
            validate_acm_i2c_read(0x58, 0x10, 0x00, 1)
                .unwrap_err()
                .is_debug_guard_violation()
        );
        assert!(
            validate_acm_i2c_read(0x58, 0x00, 0xF8, 16)
                .unwrap_err()
                .is_debug_guard_violation()
        );
    }

    #[test]
    fn blocks_crossover_biquads_and_drc_protection_writes() {
        // 0. W7 P0-1：全局页切换寄存器 reg == 0x00 在所有 Page 下必须永久拦截，防止跨页绕过。
        for page in [0x00_u8, 0x01, 0x04, 0x0F] {
            let err = validate_acm_i2c_write(0x58, page, 0x00, &[0x05, 0xAA, 0xBB]).unwrap_err();
            assert!(
                err.is_debug_guard_violation(),
                "Page 0x{page:02X}:0x00 必须被永久拦截"
            );
        }

        // 2.5 kHz 分频 Biquad 与 DRC 页（整页封锁 Page 0x05..=0x09，对齐固件 C10）与锁存位（P01:02）必须全部拦截。
        assert!(validate_acm_i2c_write(0x58, 0x01, 0x02, &[0x0C]).is_err());
        for (page, reg) in [
            (0x05, 0x00),
            (0x05, 0x03),
            (0x06, 0x00),
            (0x06, 0x70),
            (0x06, 0xB0),
            (0x07, 0x10),
            (0x08, 0x40),
            (0x09, 0x10),
            (0x09, 0x14),
            (0x09, 0x77),
        ] {
            let err = validate_acm_i2c_write(0x58, page, reg, &[0x00; 4]).unwrap_err();
            assert!(
                err.is_debug_guard_violation(),
                "Page 0x{page:02X}:0x{reg:02X} 必须被整页拦截"
            );
        }

        // Page 0x05 保护 DRC 阈值寄存器（0x4C / 0x74 / 0x9C）必须拦截。
        for reg in ACM8625S_DRC_THRESHOLD_REGS {
            let err =
                validate_acm_i2c_write(0x58, 0x05, reg, &[0x00, 0x7F, 0xFF, 0xFF]).unwrap_err();
            assert!(err.is_debug_guard_violation());
        }
        // Page 0x00 超限模拟增益必须拦截。
        assert!(validate_acm_i2c_write(0x58, 0x00, 0x0F, &[0xD0]).is_err());
        assert!(validate_acm_i2c_write(0x58, 0x00, 0x0F, &[0xCF]).is_ok());
    }

    #[test]
    fn enforces_page04_mixer_180_degree_phase_invariant_and_balance_attenuation() {
        // 合法右箱混音器：Ch1=+1.4125 (00B4CE08), Ch2=-1.4125 (FF4B31F8)。
        let valid_right_mixer = [
            0x00, 0x00, 0x00, 0x00, 0x00, 0xB4, 0xCE, 0x08, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x4B,
            0x31, 0xF8,
        ];
        assert!(validate_acm_i2c_write(0x58, 0x04, 0x20, &valid_right_mixer).is_ok());

        // 局部写入 Ch1（单独修改高音混音器）必须拦截。
        assert!(validate_acm_i2c_write(0x58, 0x04, 0x20, &[0xFF, 0x4B, 0x31, 0xF8]).is_err());

        // 整块 16 B 但单独反相 Ch1（高音变负）必须拦截。
        let inverted_ch1 = [
            0x00, 0x00, 0x00, 0x00, 0xFF, 0x4B, 0x31, 0xF8, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x4B,
            0x31, 0xF8,
        ];
        assert!(validate_acm_i2c_write(0x58, 0x04, 0x20, &inverted_ch1).is_err());

        // 整块 16 B 但取消 Ch2 180° 反相（低音变正）必须拦截。
        let uninverted_ch2 = [
            0x00, 0x00, 0x00, 0x00, 0x00, 0xB4, 0xCE, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0xB4,
            0xCE, 0x08,
        ];
        assert!(validate_acm_i2c_write(0x58, 0x04, 0x20, &uninverted_ch2).is_err());

        // Page 0x04: 0x7C..0x83 同步衰减 0 dB 合法；正增益或仅写 Ch1 必须拦截。
        let valid_bal = [0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00];
        assert!(validate_acm_i2c_write(0x5C, 0x04, 0x7C, &valid_bal).is_ok());
        let positive_bal = [0x00, 0x90, 0x00, 0x00, 0x00, 0x90, 0x00, 0x00];
        assert!(validate_acm_i2c_write(0x5C, 0x04, 0x7C, &positive_bal).is_err());
        assert!(validate_acm_i2c_write(0x5C, 0x04, 0x7C, &[0x00, 0x60, 0x00, 0x00]).is_err());

        // 未确认 acknowledge_crossover_guard 时必须拒绝。
        let unconfirmed = AcmI2cWriteRequest {
            chip_addr: 0x58,
            page: 0x04,
            reg: 0x20,
            data: valid_right_mixer.to_vec(),
            acknowledge_crossover_guard: false,
        };
        assert!(validate_acm_i2c_write_request(&unconfirmed).is_err());
    }
}
