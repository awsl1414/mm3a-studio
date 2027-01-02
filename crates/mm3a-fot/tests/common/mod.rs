//! `mm3a-fot` 黑盒集成测试共用合成 `.fot` 构造辅助模块（仅调用公开 API，不依赖 `test-utils` feature）。

#![allow(dead_code)]

use std::sync::OnceLock;

use mm3a_fot::layout::{
    BOOT_HDR_CODE_OFF_OFFSET, BOOT_HDR_CODE_SIZE_OFFSET, BOOT_HDR_CRC_OFFSET,
    BOOT_HEADER_CRC_OFFSET, BOOT_HEADER_SIZE, BOOT_KEY, BOOT_LOADER_OFFSET, BOOT_LOADER_SIZE,
    BOOT_OFFSET, BOOT_SIZE, CODE_FLASH_ADDR, CODE_HEADER, CODE_HEADER_SIZE, CODE_SIZE, CODE_START,
    CRC16_INIT, FOT_BLOCK_SIZE, FOT_CRC_KEY_MULTIPLIER, FOT_HEADER_CRC_OFFSET, FOT_INFO_CRC_OFFSET,
    FOT_ROM_PRODUCT_ID_OFFSET, FOT_SIZE, FOT_TAG_HIGH_BIT, MIRROR_OFFSET, REGION_ENTRY_CRC_OFFSET,
    REGION_ENTRY_SIZE, REGION_TABLE_CRC_OFFSET, REGION_TABLE_KEY, REGION_TABLE_OFFSET,
    REGION_TABLE_SIZE, ROM_PRODUCT_ID, SECTION_HEADER_CRC_OFFSET, SECTION_HEADER_META_SIZE,
    XCOD_KEY, XRES_BASE_ADDR, XRES_DIR_HEADER_SIZE, XRES_ENTRY_ADDR_OFFSET,
    XRES_ENTRY_COUNT_OFFSET, XRES_ENTRY_NAME_LEN, XRES_ENTRY_SIZE, XRES_ENTRY_SIZE_OFFSET,
    XRES_FLASH_ADDR, XRES_HEADER, XRES_HEADER_SIZE, XRES_KEY, XRES_MAGIC, XRES_PAD_SIZE,
    XRES_SILENT_TARGET_FLASH_ADDR, XRES_SILENT_TARGET_NAME, XRES_SILENT_TARGET_SIZE, XRES_SIZE,
    XRES_START,
};
use mm3a_fot::{PatchChunk, baseline_manifest, crc16_ccitt_false, lfsr_crypt};

fn write_u16_le(buf: &mut [u8], offset: usize, value: u16) {
    buf[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

#[allow(clippy::cast_possible_truncation)]
fn write_section(
    out: &mut [u8],
    tag: [u8; 4],
    hdr_off: usize,
    hdr_size: usize,
    data_off: usize,
    plain: &[u8],
    key: u32,
) {
    let mut hdr = [0_u8; SECTION_HEADER_META_SIZE];
    hdr[0..4].copy_from_slice(&tag.map(|b| b | FOT_TAG_HIGH_BIT));
    hdr[4..8].copy_from_slice(&(hdr_size as u32).to_le_bytes());
    hdr[8..12].copy_from_slice(&(plain.len() as u32).to_le_bytes());
    hdr[12..14].copy_from_slice(&(SECTION_HEADER_META_SIZE as u16).to_le_bytes());
    let hdr_crc = crc16_ccitt_false(&hdr[..SECTION_HEADER_CRC_OFFSET], CRC16_INIT);
    hdr[SECTION_HEADER_CRC_OFFSET..SECTION_HEADER_META_SIZE]
        .copy_from_slice(&hdr_crc.to_le_bytes());
    out[hdr_off..hdr_off + SECTION_HEADER_META_SIZE].copy_from_slice(&hdr);

    for i in 0..(plain.len() / FOT_BLOCK_SIZE) {
        let sec = &plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
        let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
        write_u16_le(out, hdr_off + SECTION_HEADER_META_SIZE + 2 * i, sec_crc);
        let enc = lfsr_crypt(sec, key ^ u32::from(sec_crc));
        let pos = data_off + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn build_boot_page(xcod_plain: &[u8], xres_plain: &[u8]) -> Vec<u8> {
    let mut boot_page = vec![0_u8; BOOT_SIZE];
    let loader_plain = vec![0x42_u8; BOOT_LOADER_SIZE];
    let boot_crc = crc16_ccitt_false(&loader_plain, CRC16_INIT);

    let mut boot_header = [0_u8; BOOT_HEADER_SIZE];
    boot_header[4..8].copy_from_slice(b"QUEN");
    boot_header[BOOT_HDR_CODE_OFF_OFFSET..BOOT_HDR_CODE_OFF_OFFSET + 4]
        .copy_from_slice(&(BOOT_LOADER_OFFSET as u32).to_le_bytes());
    boot_header[BOOT_HDR_CODE_SIZE_OFFSET..BOOT_HDR_CODE_SIZE_OFFSET + 4]
        .copy_from_slice(&(BOOT_LOADER_SIZE as u32).to_le_bytes());
    boot_header[BOOT_HDR_CRC_OFFSET..BOOT_HDR_CRC_OFFSET + 2]
        .copy_from_slice(&boot_crc.to_le_bytes());
    let bh_crc = crc16_ccitt_false(&boot_header[..BOOT_HEADER_CRC_OFFSET], CRC16_INIT);
    boot_header[BOOT_HEADER_CRC_OFFSET..BOOT_HEADER_SIZE].copy_from_slice(&bh_crc.to_le_bytes());
    boot_page[..BOOT_HEADER_SIZE].copy_from_slice(&lfsr_crypt(&boot_header, BOOT_KEY));

    let mut xres_padded = Vec::with_capacity(XRES_SIZE + XRES_PAD_SIZE);
    xres_padded.extend_from_slice(xres_plain);
    xres_padded.resize(XRES_SIZE + XRES_PAD_SIZE, 0);

    let mut region_table = [0_u8; REGION_TABLE_SIZE];
    region_table[0..4].copy_from_slice(&CODE_FLASH_ADDR.to_le_bytes());
    region_table[4..8].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
    write_u16_le(
        &mut region_table,
        REGION_ENTRY_CRC_OFFSET,
        crc16_ccitt_false(xcod_plain, CRC16_INIT),
    );
    region_table[REGION_ENTRY_CRC_OFFSET + 2] = 0;
    region_table[REGION_ENTRY_CRC_OFFSET + 3] = 1;
    region_table[REGION_ENTRY_SIZE..REGION_ENTRY_SIZE + 4]
        .copy_from_slice(&XRES_FLASH_ADDR.to_le_bytes());
    region_table[REGION_ENTRY_SIZE + 4..REGION_ENTRY_SIZE + 8]
        .copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
    write_u16_le(
        &mut region_table,
        REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET,
        crc16_ccitt_false(&xres_padded, CRC16_INIT),
    );
    region_table[REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 2] = 1;
    region_table[REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 3] = 1;

    let table_crc = crc16_ccitt_false(&region_table, CRC16_INIT);
    let table_key = REGION_TABLE_KEY ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(table_crc)));
    boot_page[REGION_TABLE_OFFSET..REGION_TABLE_OFFSET + REGION_TABLE_SIZE]
        .copy_from_slice(&lfsr_crypt(&region_table, table_key));
    write_u16_le(&mut boot_page, REGION_TABLE_CRC_OFFSET, table_crc);

    for chunk_idx in 0..(BOOT_LOADER_SIZE / FOT_BLOCK_SIZE) {
        let off = BOOT_LOADER_OFFSET + chunk_idx * FOT_BLOCK_SIZE;
        let sector_key = BOOT_KEY
            ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(boot_crc)))
            ^ ((off / FOT_BLOCK_SIZE - 1) as u32);
        let enc = lfsr_crypt(
            &loader_plain[chunk_idx * FOT_BLOCK_SIZE..(chunk_idx + 1) * FOT_BLOCK_SIZE],
            sector_key,
        );
        boot_page[off..off + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
    boot_page
}

/// 构造用于黑盒集成测试的 857,088 B 合法合成 `.fot` 容器。
pub fn synthesize_fot(xcod_plain: &[u8], xres_plain: &[u8]) -> Vec<u8> {
    assert_eq!(xcod_plain.len(), CODE_SIZE);
    assert_eq!(xres_plain.len(), XRES_SIZE);

    let mut out = vec![0_u8; FOT_SIZE];
    out[..4].copy_from_slice(b"FOT\0");
    out[FOT_ROM_PRODUCT_ID_OFFSET..FOT_ROM_PRODUCT_ID_OFFSET + 4]
        .copy_from_slice(&ROM_PRODUCT_ID.to_le_bytes());

    write_section(
        &mut out,
        *b"XCOD",
        CODE_HEADER,
        CODE_HEADER_SIZE,
        CODE_START,
        xcod_plain,
        XCOD_KEY,
    );
    write_section(
        &mut out,
        *b"XRES",
        XRES_HEADER,
        XRES_HEADER_SIZE,
        XRES_START,
        xres_plain,
        XRES_KEY,
    );
    let zero_sector = [0_u8; FOT_BLOCK_SIZE];
    for pad_idx in (XRES_SIZE / FOT_BLOCK_SIZE)..((XRES_SIZE + XRES_PAD_SIZE) / FOT_BLOCK_SIZE) {
        let enc = lfsr_crypt(&zero_sector, XRES_KEY);
        let pos = XRES_START + pad_idx * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }

    let boot_page = build_boot_page(xcod_plain, xres_plain);
    out[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE].copy_from_slice(&boot_page);

    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET,
        crc16_ccitt_false(&boot_page[..FOT_BLOCK_SIZE], CRC16_INIT),
    );
    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET + 2,
        crc16_ccitt_false(&boot_page[FOT_BLOCK_SIZE..BOOT_LOADER_OFFSET], CRC16_INIT),
    );
    let body_crc = crc16_ccitt_false(&out[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT);
    write_u16_le(&mut out, FOT_INFO_CRC_OFFSET + 4, body_crc);
    write_u16_le(
        &mut out,
        FOT_INFO_CRC_OFFSET + 6,
        crc16_ccitt_false(&boot_page, CRC16_INIT),
    );
    let hdr_crc = crc16_ccitt_false(&out[..FOT_HEADER_CRC_OFFSET], CRC16_INIT);
    write_u16_le(&mut out, FOT_HEADER_CRC_OFFSET, hdr_crc);

    let hdr = out[..FOT_BLOCK_SIZE].to_vec();
    out[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&hdr);
    out
}

/// 构造默认包含空 `XRES` 目录的合法合成 `.fot` 容器（进程内缓存不可变字节以避免重复加密 857 KiB 镜像）。
pub fn synthesize_default_fot() -> Vec<u8> {
    static DEFAULT_SYNTHETIC_FOT: OnceLock<Vec<u8>> = OnceLock::new();
    DEFAULT_SYNTHETIC_FOT
        .get_or_init(|| {
            let xcod = vec![0x55_u8; CODE_SIZE];
            let mut xres = vec![0x00_u8; XRES_SIZE];
            xres[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
            xres[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
                .copy_from_slice(&0_u32.to_le_bytes());
            synthesize_fot(&xcod, &xres)
        })
        .clone()
}

/// 构造包含 163 项条目、7 个活跃提示音与 2 个受保护 `HiFi4` 固件条目的合成 `XRES.bin`。
pub fn synthesize_163_entry_xres() -> Vec<u8> {
    let mut xres = vec![0_u8; XRES_SIZE];
    xres[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
    xres[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&163_u32.to_le_bytes());

    let silent_off = (XRES_SILENT_TARGET_FLASH_ADDR - XRES_BASE_ADDR) as usize;
    xres[silent_off..silent_off + XRES_SILENT_TARGET_SIZE as usize].fill(0xFE);
    let iram_offset = 0x1_BF60_u32;
    let iram_len = 1_568_u32;
    xres[iram_offset as usize..(iram_offset + iram_len) as usize].fill(0x33);
    let sram_offset = 0x1_C580_u32;
    let sram_len = 108_320_u32;
    xres[sram_offset as usize..(sram_offset + sram_len) as usize].fill(0x77);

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
                XRES_BASE_ADDR + iram_offset,
                iram_len,
            ),
            162 => (
                "hifi4_sram.bin".to_owned(),
                XRES_BASE_ADDR + sram_offset,
                sram_len,
            ),
            _ => (format!("res_{idx:03}.bin"), XRES_BASE_ADDR + 0x0_2000, 32),
        };
        if matches!(idx, 15 | 17 | 24 | 25 | 37 | 39 | 40) {
            cursor += 256;
        }
        let rec_start = XRES_DIR_HEADER_SIZE + idx * XRES_ENTRY_SIZE;
        let name_bytes = name.as_bytes();
        let copy_len = name_bytes.len().min(XRES_ENTRY_NAME_LEN);
        xres[rec_start..rec_start + copy_len].copy_from_slice(&name_bytes[..copy_len]);
        xres[rec_start + XRES_ENTRY_ADDR_OFFSET..rec_start + XRES_ENTRY_ADDR_OFFSET + 4]
            .copy_from_slice(&flash_addr.to_le_bytes());
        xres[rec_start + XRES_ENTRY_SIZE_OFFSET..rec_start + XRES_ENTRY_SIZE_OFFSET + 4]
            .copy_from_slice(&size.to_le_bytes());
    }
    xres
}

/// 构造包含全部 29 个全零代码洞及指定补丁块原字节的合成基线 `.fot`。
pub fn synthesize_patchable_stock_fot(chunks: &[PatchChunk]) -> Vec<u8> {
    let mut xcod = vec![0x55_u8; CODE_SIZE];
    let manifest = baseline_manifest().unwrap();
    for cave in &manifest.code_caves {
        let (s, e) = cave.xcod_range().unwrap();
        xcod[s..=e].fill(0);
    }
    for chunk in chunks {
        let off = chunk.xcod_offset as usize;
        xcod[off..off + chunk.expect_bytes.len()].copy_from_slice(&chunk.expect_bytes);
    }
    let xres = synthesize_163_entry_xres();
    synthesize_fot(&xcod, &xres)
}
