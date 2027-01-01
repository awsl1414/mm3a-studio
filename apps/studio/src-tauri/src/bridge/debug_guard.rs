//! ACM8625S 受控 I2C 地址解析与护栏验证（委托 `mm3a_core::debug_guard`）。

use mm3a_core::{
    ACM8625S_ADDR_MASTER_RIGHT, ACM8625S_ADDR_SLAVE_LEFT, is_allowed_acm_addr,
    validate_acm_i2c_read, validate_acm_i2c_write,
};
use serde_json::json;

use crate::dto::I2cRegisterSnapshotDto;
use crate::error::CommandError;

/// 严格解析双数字功放 I2C 地址字符串（仅接受 `0x58` 主右箱与 `0x5C` 副左箱）。
pub fn parse_acm_bus_address(bus_address: &str) -> Result<u8, CommandError> {
    let trimmed = bus_address.trim();
    let hex_part = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    let err_for = |display: &str| {
        CommandError::invalid_args(
            format!(
                "非法 ACM8625S I2C 地址 {display}：仅允许 0x{ACM8625S_ADDR_MASTER_RIGHT:02X}（主右箱）或 0x{ACM8625S_ADDR_SLAVE_LEFT:02X}（副左箱）"
            ),
            Some(json!({ "reason": "acm_i2c_debug_guard", "busAddress": display })),
        )
    };
    let addr = u8::from_str_radix(hex_part, 16).map_err(|_| err_for(trimmed))?;
    if !is_allowed_acm_addr(addr) {
        return Err(err_for(&format!("0x{addr:02X}")));
    }
    Ok(addr)
}

/// 校验单字节 `ACM8625S` I2C 读取参数（地址、页号、偏移白名单）。
pub fn validate_acm_single_read(bus_address: &str, page: u8, reg: u8) -> Result<u8, CommandError> {
    let addr = parse_acm_bus_address(bus_address)?;
    validate_acm_i2c_read(addr, page, reg, 1)?;
    Ok(addr)
}

/// 校验单字节 `ACM8625S` I2C 写入参数（严禁非法地址、分频区、DRC 区与 Page 0x04 单路反相）。
pub fn validate_acm_single_write(
    bus_address: &str,
    page: u8,
    reg: u8,
    value: u8,
) -> Result<u8, CommandError> {
    let addr = parse_acm_bus_address(bus_address)?;
    validate_acm_i2c_write(addr, page, reg, &[value])?;
    Ok(addr)
}

pub fn format_acm_register_snapshot(
    addr: u8,
    page: u8,
    reg: u8,
    value: u8,
    is_write: bool,
) -> I2cRegisterSnapshotDto {
    let bus_address = format!("0x{addr:02X}");
    let channel_label = if addr == ACM8625S_ADDR_MASTER_RIGHT {
        "右声道 · 主箱".to_owned()
    } else {
        "左声道 · 副箱".to_owned()
    };
    let page_hex = format!("0x{page:02X}");
    let reg_hex = format!("0x{reg:02X}");
    let value_hex = format!("0x{value:02X}");
    let decoded = if is_write {
        format!("已写入 {value_hex}（Page {page_hex} 偏移 {reg_hex}）")
    } else {
        format!("实读 Page {page_hex} 偏移 {reg_hex}")
    };
    I2cRegisterSnapshotDto {
        bus_address,
        channel_label,
        page_hex: Some(page_hex),
        reg_hex: reg_hex.clone(),
        name: format!("PAGE_{page:02X} / REG_{reg_hex}"),
        value_hex,
        decoded,
    }
}
