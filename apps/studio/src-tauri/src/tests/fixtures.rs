//! 测试专用合成 `.fot` 夹具（仅构造带代码洞与资源目录的明文段，容器封装复用 `mm3a_fot::build_synthetic_fot`）。

use mm3a_fot::{
    CODE_SIZE, XRES_BASE_ADDR, XRES_DIR_HEADER_SIZE, XRES_ENTRY_ADDR_OFFSET,
    XRES_ENTRY_COUNT_OFFSET, XRES_ENTRY_NAME_LEN, XRES_ENTRY_SIZE, XRES_ENTRY_SIZE_OFFSET,
    XRES_MAGIC, XRES_SILENT_TARGET_FLASH_ADDR, XRES_SILENT_TARGET_NAME, XRES_SILENT_TARGET_SIZE,
    XRES_SIZE, baseline_manifest, build_synthetic_fot,
};

fn build_synthetic_xcod() -> Vec<u8> {
    let mut xcod_plain = vec![0x55_u8; CODE_SIZE];
    let manifest = baseline_manifest().unwrap();
    for cave in &manifest.code_caves {
        let (start, end) = cave.xcod_range().unwrap();
        xcod_plain[start..=end].fill(0);
    }
    let module_a_expect: &[(usize, &[u8])] = &[
        (0x0000_C58A, &[0x93, 0x07, 0x30, 0x03]),
        (0x0000_C59E, &[0xB7, 0xC5, 0x00, 0x10]),
        (0x0000_C5A2, &[0x55, 0x46]),
        (0x0000_C5A4, &[0x93, 0x85, 0x85, 0x79]),
        (0x0000_C5BA, &[0x13, 0x05, 0x54, 0x01]),
        (0x0000_C5C4, &[0xA3, 0x0B, 0x24, 0x01]),
        (0x0000_C5C8, &[0x23, 0x00, 0x24, 0x03]),
        (0x0000_C5CC, &[0x23, 0x0A, 0x24, 0x05]),
        (0x0000_C5D4, &[0x13, 0x04, 0x64, 0x08]),
        (0x0000_C62A, &[0xD5, 0x47]),
    ];
    for &(off, bytes) in module_a_expect {
        xcod_plain[off..off + bytes.len()].copy_from_slice(bytes);
    }
    xcod_plain
}

fn build_synthetic_xres() -> Vec<u8> {
    let mut xres_plain = vec![0_u8; XRES_SIZE];
    xres_plain[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
    xres_plain[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&163_u32.to_le_bytes());
    let silent_off = (XRES_SILENT_TARGET_FLASH_ADDR - XRES_BASE_ADDR) as usize;
    xres_plain[silent_off..silent_off + XRES_SILENT_TARGET_SIZE as usize].fill(0xFE);
    let mut cursor = 0x0_4000_u32;
    for idx in 0..163_usize {
        let (name, flash_addr, size): (String, u32, u32) = match idx {
            6 => (
                XRES_SILENT_TARGET_NAME.to_owned(),
                XRES_SILENT_TARGET_FLASH_ADDR,
                XRES_SILENT_TARGET_SIZE,
            ),
            15 => ("en_connected.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            17 => ("en_disconnect.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            24 => ("en_max_vol.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            25 => (
                "en_mode_change.mp3".to_owned(),
                XRES_BASE_ADDR + cursor,
                256,
            ),
            37 => ("en_pairing.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            39 => ("en_poweroff.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            40 => ("en_poweron.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            161 => (
                "hifi4_iram.bin".to_owned(),
                XRES_BASE_ADDR + 0x1_BF60,
                1_568,
            ),
            162 => (
                "hifi4_sram.bin".to_owned(),
                XRES_BASE_ADDR + 0x1_C580,
                108_320,
            ),
            _ => (format!("res_{idx:03}.bin"), XRES_BASE_ADDR + 0x0_2000, 32),
        };
        if matches!(idx, 15 | 17 | 24 | 25 | 37 | 39 | 40) {
            cursor += 256;
        }
        let rec_start = XRES_DIR_HEADER_SIZE + idx * XRES_ENTRY_SIZE;
        let nb = name.as_bytes();
        let copy_len = nb.len().min(XRES_ENTRY_NAME_LEN);
        xres_plain[rec_start..rec_start + copy_len].copy_from_slice(&nb[..copy_len]);
        xres_plain[rec_start + XRES_ENTRY_ADDR_OFFSET..rec_start + XRES_ENTRY_ADDR_OFFSET + 4]
            .copy_from_slice(&flash_addr.to_le_bytes());
        xres_plain[rec_start + XRES_ENTRY_SIZE_OFFSET..rec_start + XRES_ENTRY_SIZE_OFFSET + 4]
            .copy_from_slice(&size.to_le_bytes());
    }
    xres_plain
}

pub(super) fn build_synthetic_stock_fot_for_tests() -> Vec<u8> {
    let xcod_plain = build_synthetic_xcod();
    let xres_plain = build_synthetic_xres();
    build_synthetic_fot(&xcod_plain, &xres_plain)
}
