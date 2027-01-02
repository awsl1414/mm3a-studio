//! 离线合成 `.fot` 容器构造夹具（仅在 `test` 或 `test-utils` feature 下编译）。

use std::sync::OnceLock;

use crate::crypto::{crc16_ccitt_false, lfsr_crypt, write_u16_le};
use crate::layout::{
    BOOT_HDR_CODE_OFF_OFFSET, BOOT_HDR_CODE_SIZE_OFFSET, BOOT_HDR_CRC_OFFSET,
    BOOT_HEADER_CRC_OFFSET, BOOT_HEADER_SIZE, BOOT_KEY, BOOT_LOADER_OFFSET, BOOT_LOADER_SIZE,
    BOOT_OFFSET, BOOT_SIZE, CODE_FLASH_ADDR, CODE_HEADER, CODE_HEADER_SIZE, CODE_SIZE, CODE_START,
    CRC16_INIT, FOT_BLOCK_SIZE, FOT_CRC_KEY_MULTIPLIER, FOT_HEADER_CRC_OFFSET, FOT_INFO_CRC_OFFSET,
    FOT_ROM_PRODUCT_ID_OFFSET, FOT_SIZE, FOT_TAG_HIGH_BIT, MIRROR_OFFSET, REGION_ENTRY_CRC_OFFSET,
    REGION_ENTRY_SIZE, REGION_TABLE_CRC_OFFSET, REGION_TABLE_KEY, REGION_TABLE_OFFSET,
    REGION_TABLE_SIZE, ROM_PRODUCT_ID, SECTION_HEADER_CRC_OFFSET, SECTION_HEADER_META_SIZE,
    XCOD_KEY, XRES_ENTRY_COUNT_OFFSET, XRES_FLASH_ADDR, XRES_HEADER, XRES_HEADER_SIZE, XRES_KEY,
    XRES_MAGIC, XRES_PAD_SIZE, XRES_SIZE, XRES_START,
};

/// 构造用于离线单元测试的 857,088 字节合法合成 `.fot` 容器。
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
pub fn build_synthetic_fot(xcod_plain: &[u8], xres_plain: &[u8]) -> Vec<u8> {
    assert_eq!(xcod_plain.len(), CODE_SIZE);
    assert_eq!(xres_plain.len(), XRES_SIZE);

    let mut out = vec![0_u8; FOT_SIZE];
    out[..4].copy_from_slice(b"FOT\0");
    out[FOT_ROM_PRODUCT_ID_OFFSET..FOT_ROM_PRODUCT_ID_OFFSET + 4]
        .copy_from_slice(&ROM_PRODUCT_ID.to_le_bytes());

    let mut xcod_hdr = [0_u8; SECTION_HEADER_META_SIZE];
    xcod_hdr[0..4].copy_from_slice(&[
        b'X' | FOT_TAG_HIGH_BIT,
        b'C' | FOT_TAG_HIGH_BIT,
        b'O' | FOT_TAG_HIGH_BIT,
        b'D' | FOT_TAG_HIGH_BIT,
    ]);
    xcod_hdr[4..8].copy_from_slice(&(CODE_HEADER_SIZE as u32).to_le_bytes());
    xcod_hdr[8..12].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
    xcod_hdr[12..14].copy_from_slice(&(SECTION_HEADER_META_SIZE as u16).to_le_bytes());
    let xcod_hdr_crc = crc16_ccitt_false(&xcod_hdr[..SECTION_HEADER_CRC_OFFSET], CRC16_INIT);
    xcod_hdr[SECTION_HEADER_CRC_OFFSET..SECTION_HEADER_META_SIZE]
        .copy_from_slice(&xcod_hdr_crc.to_le_bytes());
    out[CODE_HEADER..CODE_HEADER + SECTION_HEADER_META_SIZE].copy_from_slice(&xcod_hdr);

    for i in 0..(CODE_SIZE / FOT_BLOCK_SIZE) {
        let sec = &xcod_plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
        let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
        write_u16_le(
            &mut out,
            CODE_HEADER + SECTION_HEADER_META_SIZE + 2 * i,
            sec_crc,
        );
        let enc = lfsr_crypt(sec, XCOD_KEY ^ u32::from(sec_crc));
        let pos = CODE_START + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }

    // XRES 末尾保留 3 个 4 KiB 对齐零扇区。
    let mut xres_hdr = [0_u8; SECTION_HEADER_META_SIZE];
    xres_hdr[0..4].copy_from_slice(&[
        b'X' | FOT_TAG_HIGH_BIT,
        b'R' | FOT_TAG_HIGH_BIT,
        b'E' | FOT_TAG_HIGH_BIT,
        b'S' | FOT_TAG_HIGH_BIT,
    ]);
    xres_hdr[4..8].copy_from_slice(&(XRES_HEADER_SIZE as u32).to_le_bytes());
    xres_hdr[8..12].copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
    xres_hdr[12..14].copy_from_slice(&(SECTION_HEADER_META_SIZE as u16).to_le_bytes());
    let xres_hdr_crc = crc16_ccitt_false(&xres_hdr[..SECTION_HEADER_CRC_OFFSET], CRC16_INIT);
    xres_hdr[SECTION_HEADER_CRC_OFFSET..SECTION_HEADER_META_SIZE]
        .copy_from_slice(&xres_hdr_crc.to_le_bytes());
    out[XRES_HEADER..XRES_HEADER + SECTION_HEADER_META_SIZE].copy_from_slice(&xres_hdr);

    for i in 0..(XRES_SIZE / FOT_BLOCK_SIZE) {
        let sec = &xres_plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
        let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
        write_u16_le(
            &mut out,
            XRES_HEADER + SECTION_HEADER_META_SIZE + 2 * i,
            sec_crc,
        );
        let enc = lfsr_crypt(sec, XRES_KEY ^ u32::from(sec_crc));
        let pos = XRES_START + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
    let zero_sector = [0_u8; FOT_BLOCK_SIZE];
    for pad_idx in (XRES_SIZE / FOT_BLOCK_SIZE)..((XRES_SIZE + XRES_PAD_SIZE) / FOT_BLOCK_SIZE) {
        let enc = lfsr_crypt(&zero_sector, XRES_KEY);
        let pos = XRES_START + pad_idx * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }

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

/// 构造默认包含合法 `XRES` 空目录的合成 `.fot` 容器（进程内缓存不可变字节以避免重复加密 857 KiB 镜像）。
pub fn build_default_synthetic_fot() -> Vec<u8> {
    static DEFAULT_SYNTHETIC_FOT: OnceLock<Vec<u8>> = OnceLock::new();
    DEFAULT_SYNTHETIC_FOT
        .get_or_init(|| {
            let xcod = vec![0x55_u8; CODE_SIZE];
            let mut xres = vec![0x00_u8; XRES_SIZE];
            xres[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
            xres[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
                .copy_from_slice(&0_u32.to_le_bytes());
            build_synthetic_fot(&xcod, &xres)
        })
        .clone()
}
