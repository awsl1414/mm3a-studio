//! 离线合成测试用 `.fot` 容器构建器（仅依赖 `mm3a-fot` 公开常量与加密函数，无需 `test-utils`）。

use mm3a_fot::layout::{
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
use mm3a_fot::{crc16_ccitt_false, lfsr_crypt};

fn build_section_header(tag: [u8; 4], header_size: usize, data_size: usize) -> Vec<u8> {
    let mut hdr = vec![0_u8; header_size];
    let magic = [
        tag[0] | FOT_TAG_HIGH_BIT,
        tag[1] | FOT_TAG_HIGH_BIT,
        tag[2] | FOT_TAG_HIGH_BIT,
        tag[3] | FOT_TAG_HIGH_BIT,
    ];
    hdr[0..4].copy_from_slice(&magic);
    if let Ok(hs) = u32::try_from(header_size) {
        hdr[4..8].copy_from_slice(&hs.to_le_bytes());
    }
    if let Ok(ds) = u32::try_from(data_size) {
        hdr[8..12].copy_from_slice(&ds.to_le_bytes());
    }
    if let Ok(meta_size) = u16::try_from(SECTION_HEADER_META_SIZE) {
        hdr[12..14].copy_from_slice(&meta_size.to_le_bytes());
    }
    let hdr_crc = crc16_ccitt_false(&hdr[0..SECTION_HEADER_CRC_OFFSET], CRC16_INIT);
    hdr[SECTION_HEADER_CRC_OFFSET..SECTION_HEADER_META_SIZE]
        .copy_from_slice(&hdr_crc.to_le_bytes());
    hdr
}

fn build_boot_page(xcod: &[u8], xres: &[u8], boot_loader: &[u8]) -> Vec<u8> {
    let mut boot = vec![0_u8; BOOT_SIZE];
    let mut boot_hdr = [0_u8; BOOT_HEADER_SIZE];
    boot_hdr[4..8].copy_from_slice(b"QUEN");
    let boot_crc = crc16_ccitt_false(boot_loader, CRC16_INIT);
    boot_hdr[BOOT_HDR_CODE_OFF_OFFSET..BOOT_HDR_CODE_OFF_OFFSET + 4]
        .copy_from_slice(&(u32::try_from(BOOT_LOADER_OFFSET).unwrap_or(0)).to_le_bytes());
    boot_hdr[BOOT_HDR_CODE_SIZE_OFFSET..BOOT_HDR_CODE_SIZE_OFFSET + 4]
        .copy_from_slice(&(u32::try_from(BOOT_LOADER_SIZE).unwrap_or(0)).to_le_bytes());
    boot_hdr[BOOT_HDR_CRC_OFFSET..BOOT_HDR_CRC_OFFSET + 2].copy_from_slice(&boot_crc.to_le_bytes());
    let boot_hdr_crc = crc16_ccitt_false(&boot_hdr[0..BOOT_HEADER_CRC_OFFSET], CRC16_INIT);
    boot_hdr[BOOT_HEADER_CRC_OFFSET..BOOT_HEADER_SIZE].copy_from_slice(&boot_hdr_crc.to_le_bytes());
    boot[0..BOOT_HEADER_SIZE].copy_from_slice(&lfsr_crypt(&boot_hdr, BOOT_KEY));

    for (idx, chunk) in boot_loader
        .as_chunks::<FOT_BLOCK_SIZE>()
        .0
        .iter()
        .enumerate()
    {
        let sec_idx = u32::try_from(idx + 1).unwrap_or(0);
        let sector_key =
            BOOT_KEY ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(boot_crc))) ^ sec_idx;
        let enc = lfsr_crypt(chunk, sector_key);
        let off = BOOT_LOADER_OFFSET + idx * FOT_BLOCK_SIZE;
        boot[off..off + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }

    let mut xres_padded = Vec::with_capacity(XRES_SIZE + XRES_PAD_SIZE);
    xres_padded.extend_from_slice(xres);
    xres_padded.resize(XRES_SIZE + XRES_PAD_SIZE, 0);

    let mut region_table = [0_u8; REGION_TABLE_SIZE];
    region_table[0..4].copy_from_slice(&CODE_FLASH_ADDR.to_le_bytes());
    region_table[4..8].copy_from_slice(&(u32::try_from(CODE_SIZE).unwrap_or(0)).to_le_bytes());
    region_table[8..12].copy_from_slice(&0_u32.to_le_bytes());
    region_table[REGION_ENTRY_CRC_OFFSET..REGION_ENTRY_CRC_OFFSET + 2]
        .copy_from_slice(&crc16_ccitt_false(xcod, CRC16_INIT).to_le_bytes());
    region_table[REGION_ENTRY_CRC_OFFSET + 2] = 0;
    region_table[REGION_ENTRY_CRC_OFFSET + 3] = 1;

    region_table[REGION_ENTRY_SIZE..REGION_ENTRY_SIZE + 4]
        .copy_from_slice(&XRES_FLASH_ADDR.to_le_bytes());
    region_table[REGION_ENTRY_SIZE + 4..REGION_ENTRY_SIZE + 8]
        .copy_from_slice(&(u32::try_from(XRES_SIZE).unwrap_or(0)).to_le_bytes());
    region_table[REGION_ENTRY_SIZE + 8..REGION_ENTRY_SIZE + 12]
        .copy_from_slice(&0_u32.to_le_bytes());
    region_table[REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET
        ..REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 2]
        .copy_from_slice(&crc16_ccitt_false(&xres_padded, CRC16_INIT).to_le_bytes());
    region_table[REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 2] = 1;
    region_table[REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET + 3] = 1;

    let table_crc = crc16_ccitt_false(&region_table, CRC16_INIT);
    let table_key = REGION_TABLE_KEY ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(table_crc)));
    boot[REGION_TABLE_OFFSET..REGION_TABLE_OFFSET + REGION_TABLE_SIZE]
        .copy_from_slice(&lfsr_crypt(&region_table, table_key));
    boot[REGION_TABLE_CRC_OFFSET..REGION_TABLE_CRC_OFFSET + 2]
        .copy_from_slice(&table_crc.to_le_bytes());
    boot
}

/// 生成一个可通过 `mm3a-fot::inspect_fot` 与 Python `mm3a_fot_tool.py parse_fot` 完整校验的合成 `.fot`。
///
/// 该镜像不包含任何官方专有字节，仅用于离线跨语言互验与 CI 集成测试。
pub fn build_synthetic_fot(xcod_fill: u8) -> Vec<u8> {
    let xcod = vec![xcod_fill; CODE_SIZE];
    let mut xres = vec![0_u8; XRES_SIZE];
    xres[0..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
    xres[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&0_u32.to_le_bytes());
    build_synthetic_fot_with_payloads(&xcod, &xres)
}

/// 以自定义明文 `XCOD` / `XRES` 字节生成合成 `.fot` 容器。
pub fn build_synthetic_fot_with_payloads(xcod: &[u8], xres: &[u8]) -> Vec<u8> {
    let boot_loader = vec![0_u8; BOOT_LOADER_SIZE];

    let mut out = vec![0_u8; FOT_SIZE];
    out[0..4].copy_from_slice(b"FOT\0");
    out[FOT_ROM_PRODUCT_ID_OFFSET..FOT_ROM_PRODUCT_ID_OFFSET + 4]
        .copy_from_slice(&ROM_PRODUCT_ID.to_le_bytes());

    // XCOD 段头、按扇区 CRC-16 与对称 LFSR 加密
    let mut xcod_hdr = build_section_header(*b"XCOD", CODE_HEADER_SIZE, CODE_SIZE);
    for (i, sector) in xcod.as_chunks::<FOT_BLOCK_SIZE>().0.iter().enumerate() {
        let init = u16::try_from(i + 1).unwrap_or(0);
        let sec_crc = crc16_ccitt_false(sector, init);
        let crc_off = SECTION_HEADER_META_SIZE + i * 2;
        xcod_hdr[crc_off..crc_off + 2].copy_from_slice(&sec_crc.to_le_bytes());
        let enc = lfsr_crypt(sector, XCOD_KEY ^ u32::from(sec_crc));
        let pos = CODE_START + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
    out[CODE_HEADER..CODE_HEADER + CODE_HEADER_SIZE].copy_from_slice(&xcod_hdr);

    // XRES 段头、按扇区 CRC-16、对称 LFSR 加密及 3 个对齐零填充扇区
    let mut xres_hdr = build_section_header(*b"XRES", XRES_HEADER_SIZE, XRES_SIZE);
    let xres_sectors = XRES_SIZE / FOT_BLOCK_SIZE;
    for (i, sector) in xres.as_chunks::<FOT_BLOCK_SIZE>().0.iter().enumerate() {
        let init = u16::try_from(i + 1).unwrap_or(0);
        let sec_crc = crc16_ccitt_false(sector, init);
        let crc_off = SECTION_HEADER_META_SIZE + i * 2;
        xres_hdr[crc_off..crc_off + 2].copy_from_slice(&sec_crc.to_le_bytes());
        let enc = lfsr_crypt(sector, XRES_KEY ^ u32::from(sec_crc));
        let pos = XRES_START + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
    let zero_sector = [0_u8; FOT_BLOCK_SIZE];
    let pad_sectors = XRES_PAD_SIZE / FOT_BLOCK_SIZE;
    for pad_idx in xres_sectors..(xres_sectors + pad_sectors) {
        let crc_off = SECTION_HEADER_META_SIZE + pad_idx * 2;
        xres_hdr[crc_off..crc_off + 2].copy_from_slice(&0_u16.to_le_bytes());
        let enc = lfsr_crypt(&zero_sector, XRES_KEY);
        let pos = XRES_START + pad_idx * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
    }
    out[XRES_HEADER..XRES_HEADER + XRES_HEADER_SIZE].copy_from_slice(&xres_hdr);

    // Boot 页（boot_header + region_table + boot_loader）
    let boot = build_boot_page(xcod, xres, &boot_loader);
    out[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE].copy_from_slice(&boot);

    // 写入 INFO 四元 CRC 与 FOT 头 CRC，并复制头部镜像至 MIRROR_OFFSET。
    let c0 = crc16_ccitt_false(&boot[0..FOT_BLOCK_SIZE], CRC16_INIT);
    let c1 = crc16_ccitt_false(&boot[FOT_BLOCK_SIZE..BOOT_LOADER_OFFSET], CRC16_INIT);
    let c2 = crc16_ccitt_false(&out[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT);
    let c3 = crc16_ccitt_false(&boot, CRC16_INIT);
    out[FOT_INFO_CRC_OFFSET..FOT_INFO_CRC_OFFSET + 2].copy_from_slice(&c0.to_le_bytes());
    out[FOT_INFO_CRC_OFFSET + 2..FOT_INFO_CRC_OFFSET + 4].copy_from_slice(&c1.to_le_bytes());
    out[FOT_INFO_CRC_OFFSET + 4..FOT_INFO_CRC_OFFSET + 6].copy_from_slice(&c2.to_le_bytes());
    out[FOT_INFO_CRC_OFFSET + 6..FOT_INFO_CRC_OFFSET + 8].copy_from_slice(&c3.to_le_bytes());

    let head_crc = crc16_ccitt_false(&out[0..FOT_HEADER_CRC_OFFSET], CRC16_INIT);
    out[FOT_HEADER_CRC_OFFSET..FOT_HEADER_CRC_OFFSET + 2].copy_from_slice(&head_crc.to_le_bytes());
    let mirror = out[0..FOT_BLOCK_SIZE].to_vec();
    out[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&mirror);
    out
}
