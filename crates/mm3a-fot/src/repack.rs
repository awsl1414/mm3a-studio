//! Bluetrum `.fot` 容器重打包器（含完整级联校验自检）。

use crate::crypto::{crc16_ccitt_false, lfsr_crypt, read_u16_le, write_u16_le};
use crate::layout::{
    BOOT_LOADER_OFFSET, BOOT_OFFSET, BOOT_SIZE, CODE_HEADER, CODE_SIZE, CODE_START, CRC16_INIT,
    FOT_BLOCK_SIZE, FOT_CRC_KEY_MULTIPLIER, FOT_HEADER_CRC_OFFSET, FOT_INFO_CRC_OFFSET, FotError,
    MIRROR_OFFSET, REGION_ENTRY_CRC_OFFSET, REGION_ENTRY_SIZE, REGION_TABLE_CRC_OFFSET,
    REGION_TABLE_KEY, REGION_TABLE_OFFSET, REGION_TABLE_SIZE, SECTION_HEADER_META_SIZE, XCOD_KEY,
    XRES_HEADER, XRES_KEY, XRES_PAD_SIZE, XRES_SIZE, XRES_START,
};
use crate::unpack::unpack_fot;

fn encrypt_region_sectors(
    out: &mut [u8],
    plain: &[u8],
    header_offset: usize,
    data_start: usize,
    base_key: u32,
) {
    let sectors = plain.len() / FOT_BLOCK_SIZE;
    for i in 0..sectors {
        let sector = &plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
        #[allow(clippy::cast_possible_truncation)]
        let sec_crc = crc16_ccitt_false(sector, (i + 1) as u16);
        write_u16_le(
            out,
            header_offset + SECTION_HEADER_META_SIZE + 2 * i,
            sec_crc,
        );
        let encrypted = lfsr_crypt(sector, base_key ^ u32::from(sec_crc));
        let pos = data_start + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&encrypted);
    }
}

/// 基于 `stock_fot` 替换 `XCOD`（可选替换 `XRES`）重建合法 MM3A `.fot` 容器，
/// 并在返回前执行完整级联自检。
pub fn repack_fot(
    stock_fot: &[u8],
    new_xcod: &[u8],
    new_xres: Option<&[u8]>,
) -> Result<Vec<u8>, FotError> {
    let parsed = unpack_fot(stock_fot)?;
    if new_xcod.len() != CODE_SIZE {
        return Err(FotError::InvalidReplacementSize {
            name: "XCOD",
            actual: new_xcod.len(),
            expected: CODE_SIZE,
        });
    }
    if let Some(xres_bytes) = new_xres
        && xres_bytes.len() != XRES_SIZE
    {
        return Err(FotError::InvalidReplacementSize {
            name: "XRES",
            actual: xres_bytes.len(),
            expected: XRES_SIZE,
        });
    }

    let mut out = stock_fot.to_vec();

    // 重新加密 XCOD 各扇区并回写扇区 CRC 表。
    encrypt_region_sectors(&mut out, new_xcod, CODE_HEADER, CODE_START, XCOD_KEY);

    // 更新 region_table 聚合 CRC；若替换了 XRES 则同步重加密并保留 3 个 4 KiB 对齐零扇区。
    let mut table = parsed.region_table;
    write_u16_le(
        &mut table,
        REGION_ENTRY_CRC_OFFSET,
        crc16_ccitt_false(new_xcod, CRC16_INIT),
    );

    if let Some(xres_bytes) = new_xres {
        encrypt_region_sectors(&mut out, xres_bytes, XRES_HEADER, XRES_START, XRES_KEY);
        let xres_sectors = XRES_SIZE / FOT_BLOCK_SIZE;
        let zero_sector = [0_u8; FOT_BLOCK_SIZE];
        let total_xres_sectors = (XRES_SIZE + XRES_PAD_SIZE) / FOT_BLOCK_SIZE;
        for pad_idx in xres_sectors..total_xres_sectors {
            let pad_crc = read_u16_le(&out, XRES_HEADER + SECTION_HEADER_META_SIZE + 2 * pad_idx);
            let encrypted = lfsr_crypt(&zero_sector, XRES_KEY ^ u32::from(pad_crc));
            let pos = XRES_START + pad_idx * FOT_BLOCK_SIZE;
            out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&encrypted);
        }
        let mut padded = Vec::with_capacity(XRES_SIZE + XRES_PAD_SIZE);
        padded.extend_from_slice(xres_bytes);
        padded.resize(XRES_SIZE + XRES_PAD_SIZE, 0);
        write_u16_le(
            &mut table,
            REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET,
            crc16_ccitt_false(&padded, CRC16_INIT),
        );
    }

    // 重加密 region_table，依次更新 Boot 页、INFO 四元 CRC、头 CRC 与 0xD0200 镜像备份。
    let table_crc = crc16_ccitt_false(&table, CRC16_INIT);
    let table_key = REGION_TABLE_KEY ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(table_crc)));
    let enc_table = lfsr_crypt(&table, table_key);
    out[BOOT_OFFSET + REGION_TABLE_OFFSET..BOOT_OFFSET + REGION_TABLE_OFFSET + REGION_TABLE_SIZE]
        .copy_from_slice(&enc_table);
    write_u16_le(&mut out, BOOT_OFFSET + REGION_TABLE_CRC_OFFSET, table_crc);

    let boot_crc_0 = crc16_ccitt_false(&out[BOOT_OFFSET..BOOT_OFFSET + FOT_BLOCK_SIZE], CRC16_INIT);
    let boot_crc_1 = crc16_ccitt_false(
        &out[BOOT_OFFSET + FOT_BLOCK_SIZE..BOOT_OFFSET + BOOT_LOADER_OFFSET],
        CRC16_INIT,
    );
    let body_crc = crc16_ccitt_false(&out[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT);
    let boot_all_crc = crc16_ccitt_false(&out[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE], CRC16_INIT);
    write_u16_le(&mut out, FOT_INFO_CRC_OFFSET, boot_crc_0);
    write_u16_le(&mut out, FOT_INFO_CRC_OFFSET + 2, boot_crc_1);
    write_u16_le(&mut out, FOT_INFO_CRC_OFFSET + 4, body_crc);
    write_u16_le(&mut out, FOT_INFO_CRC_OFFSET + 6, boot_all_crc);

    let hdr_crc = crc16_ccitt_false(&out[..FOT_HEADER_CRC_OFFSET], CRC16_INIT);
    write_u16_le(&mut out, FOT_HEADER_CRC_OFFSET, hdr_crc);
    let hdr_copy = out[..FOT_BLOCK_SIZE].to_vec();
    out[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&hdr_copy);

    let verified = unpack_fot(&out)?;
    if verified.xcod != new_xcod {
        return Err(FotError::RepackVerificationFailed {
            reason: "重打包后解出的 XCOD 与输入不一致",
        });
    }
    if let Some(expected_xres) = new_xres
        && verified.xres != expected_xres
    {
        return Err(FotError::RepackVerificationFailed {
            reason: "重打包后解出的 XRES 与输入不一致",
        });
    }

    Ok(out)
}
