//! 已解密 `XRES.bin` 资源归档目录解析器。

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::crypto::read_u32_le;
use crate::layout::{
    FotError, XRES_BASE_ADDR, XRES_DIR_HEADER_SIZE, XRES_ENTRY_COUNT_OFFSET, XRES_ENTRY_NAME_LEN,
    XRES_ENTRY_SIZE, XRES_ENTRY_SIZE_OFFSET, XRES_MAGIC, XRES_MAGIC_PREVIEW_LEN, XresEntry,
};

/// 解析已解密 `XRES.bin` 归档中的全部目录项，目录损坏时 fail-closed 报错。
pub fn parse_xres(xres: &[u8]) -> Result<Vec<XresEntry>, FotError> {
    if xres.len() < XRES_DIR_HEADER_SIZE || xres[..XRES_MAGIC.len()] != XRES_MAGIC {
        return Err(FotError::InvalidXres {
            reason: "无效的 XRES 魔数（期望 C5 CE D4 D2）".to_owned(),
        });
    }
    let count = read_u32_le(xres, XRES_ENTRY_COUNT_OFFSET) as usize;
    let dir_end = XRES_DIR_HEADER_SIZE.saturating_add(count.saturating_mul(XRES_ENTRY_SIZE));
    if dir_end > xres.len() {
        return Err(FotError::InvalidXres {
            reason: format!("目录被截断：count={count}, len={}", xres.len()),
        });
    }

    let mut entries = Vec::with_capacity(count);
    let mut seen_names: BTreeSet<String> = BTreeSet::new();
    for idx in 0..count {
        let rec_start = XRES_DIR_HEADER_SIZE + idx * XRES_ENTRY_SIZE;
        let rec = &xres[rec_start..rec_start + XRES_ENTRY_SIZE];
        let raw_name = &rec[..XRES_ENTRY_NAME_LEN];
        let nul = raw_name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(XRES_ENTRY_NAME_LEN);
        let name = String::from_utf8_lossy(&raw_name[..nul]).into_owned();
        if !seen_names.insert(name.clone()) {
            return Err(FotError::InvalidXres {
                reason: format!("目录项 {idx} 存在重复名称 `{name}`"),
            });
        }
        let flash_addr = read_u32_le(rec, XRES_ENTRY_NAME_LEN);
        let size = read_u32_le(rec, XRES_ENTRY_SIZE_OFFSET) as usize;
        if flash_addr < XRES_BASE_ADDR {
            return Err(FotError::InvalidXres {
                reason: format!("目录项 {idx}（{name}）的 flash_addr 低于 0x{XRES_BASE_ADDR:08X}"),
            });
        }
        let offset = (flash_addr - XRES_BASE_ADDR) as usize;
        if offset.saturating_add(size) > xres.len() {
            return Err(FotError::InvalidXres {
                reason: format!("目录项 {idx}（{name}）越界"),
            });
        }
        let magic_len = size.min(XRES_MAGIC_PREVIEW_LEN);
        let mut magic_hex = String::with_capacity(magic_len * 2);
        for &b in &xres[offset..offset + magic_len] {
            let _ = write!(&mut magic_hex, "{b:02x}");
        }
        entries.push(XresEntry {
            index: idx,
            name,
            flash_addr,
            offset,
            size,
            magic_hex,
        });
    }
    Ok(entries)
}
