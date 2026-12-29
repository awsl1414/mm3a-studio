//! Bluetrum `.fot` 容器四重 fail-closed 解包与检查器。

use crate::crypto::{crc16_ccitt_false, lfsr_crypt, read_u16_le, read_u32_le, sha256_hex};
use crate::layout::{
    BOOT_HDR_CODE_OFF_OFFSET, BOOT_HDR_CODE_SIZE_OFFSET, BOOT_HDR_CRC_OFFSET,
    BOOT_HEADER_CRC_OFFSET, BOOT_HEADER_SIZE, BOOT_KEY, BOOT_LOADER_OFFSET, BOOT_LOADER_SIZE,
    BOOT_OFFSET, BOOT_SIZE, CODE_FLASH_ADDR, CODE_HEADER, CODE_HEADER_SIZE, CODE_SIZE, CRC16_INIT,
    FOT_BLOCK_SIZE, FOT_CRC_KEY_MULTIPLIER, FOT_HEADER_CRC_OFFSET, FOT_INFO_CRC_OFFSET,
    FOT_ROM_PRODUCT_ID_OFFSET, FOT_SIZE, FOT_TAG_HIGH_BIT, FotError, FotImage, FotInspection,
    INFO_BLOCK_END, INFO_BLOCK_OFFSET, MIRROR_OFFSET, QUALCOMM_APPUHDR5_MAGIC,
    REGION_ENTRY_CRC_OFFSET, REGION_ENTRY_SIZE, REGION_TABLE_CRC_OFFSET, REGION_TABLE_KEY,
    REGION_TABLE_OFFSET, REGION_TABLE_SIZE, ROM_PRODUCT_ID, RegionDesc, SECTION_HEADER_CRC_OFFSET,
    SECTION_HEADER_META_SIZE, XCOD_KEY, XRES_FLASH_ADDR, XRES_HEADER, XRES_HEADER_SIZE, XRES_KEY,
    XRES_PAD_SIZE, XRES_SIZE,
};
use crate::manifest::{baseline_manifest, known_official_version, match_rejected_firmware};
use crate::xres::parse_xres;

struct RegionSpec {
    name: &'static str,
    magic: [u8; 4],
    flash_addr: u32,
    length: usize,
    hdr_off: usize,
    hdr_size: usize,
    key: u32,
    padded_len: usize,
}

/// 校验 `.fot` 容器内的全部头、镜像备份、ROM Product ID、`LFSR` 扇区与 CRC，并返回解密后的分区。
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
pub fn unpack_fot(container: &[u8]) -> Result<FotImage, FotError> {
    // 确认内嵌 manifest.json 与协议常量一致，防止构建期真相源漂移。
    let _ = baseline_manifest()?;

    // 勘误 E-10：显式拒绝官方误标为 MM3A-1.2.2.bin 的 Qualcomm QCC514Xx 镜像。
    if container.len() >= QUALCOMM_APPUHDR5_MAGIC.len()
        && &container[..QUALCOMM_APPUHDR5_MAGIC.len()] == QUALCOMM_APPUHDR5_MAGIC
    {
        return Err(FotError::MislabeledQualcommImage {
            size: container.len(),
        });
    }

    let fot_sha256 = sha256_hex(container);
    if let Some(rejected) = match_rejected_firmware(&fot_sha256) {
        return Err(FotError::RejectedByManifest {
            version: rejected.version.clone(),
            reason: rejected.reason.clone(),
        });
    }

    if container.len() != FOT_SIZE {
        return Err(FotError::InvalidSize {
            actual: container.len(),
            expected: FOT_SIZE,
        });
    }

    let magic = [container[0], container[1], container[2], container[3]];
    if &magic != b"FOT\0" {
        return Err(FotError::InvalidMagic { actual: magic });
    }

    let rom_product_id = read_u32_le(container, FOT_ROM_PRODUCT_ID_OFFSET);
    if rom_product_id != ROM_PRODUCT_ID {
        return Err(FotError::InvalidProductId {
            actual: rom_product_id,
            expected: ROM_PRODUCT_ID,
        });
    }

    if container[..FOT_BLOCK_SIZE] != container[MIRROR_OFFSET..BOOT_OFFSET] {
        return Err(FotError::HeaderMirrorMismatch);
    }

    let hdr_crc_stored = read_u16_le(container, FOT_HEADER_CRC_OFFSET);
    let hdr_crc_calc = crc16_ccitt_false(&container[..FOT_HEADER_CRC_OFFSET], CRC16_INIT);
    if hdr_crc_stored != hdr_crc_calc {
        return Err(FotError::HeaderCrcMismatch {
            stored: hdr_crc_stored,
            calculated: hdr_crc_calc,
        });
    }

    let boot_page = &container[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE];
    let expected_crcs = [
        crc16_ccitt_false(&boot_page[..FOT_BLOCK_SIZE], CRC16_INIT),
        crc16_ccitt_false(&boot_page[FOT_BLOCK_SIZE..BOOT_LOADER_OFFSET], CRC16_INIT),
        crc16_ccitt_false(&container[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT),
        crc16_ccitt_false(boot_page, CRC16_INIT),
    ];
    let stored_crcs = [
        read_u16_le(container, FOT_INFO_CRC_OFFSET),
        read_u16_le(container, FOT_INFO_CRC_OFFSET + 2),
        read_u16_le(container, FOT_INFO_CRC_OFFSET + 4),
        read_u16_le(container, FOT_INFO_CRC_OFFSET + 6),
    ];
    if stored_crcs != expected_crcs {
        return Err(FotError::InfoCrcMismatch {
            stored: stored_crcs,
            calculated: expected_crcs,
        });
    }

    let boot_header = lfsr_crypt(&boot_page[..BOOT_HEADER_SIZE], BOOT_KEY);
    let boot_tag = [
        boot_header[4],
        boot_header[5],
        boot_header[6],
        boot_header[7],
    ];
    if &boot_tag != b"QUEN" {
        return Err(FotError::InvalidBootTag { actual: boot_tag });
    }
    let bh_crc_stored = read_u16_le(&boot_header, BOOT_HEADER_CRC_OFFSET);
    let bh_crc_calc = crc16_ccitt_false(&boot_header[..BOOT_HEADER_CRC_OFFSET], CRC16_INIT);
    if bh_crc_stored != bh_crc_calc {
        return Err(FotError::BootHeaderCrcMismatch {
            stored: bh_crc_stored,
            calculated: bh_crc_calc,
        });
    }

    let code_off = read_u32_le(&boot_header, BOOT_HDR_CODE_OFF_OFFSET);
    let code_size = read_u32_le(&boot_header, BOOT_HDR_CODE_SIZE_OFFSET);
    let boot_crc = read_u16_le(&boot_header, BOOT_HDR_CRC_OFFSET);
    if (code_off, code_size) != (BOOT_LOADER_OFFSET as u32, BOOT_LOADER_SIZE as u32) {
        return Err(FotError::InvalidBootstrapLayout {
            offset: code_off,
            size: code_size,
        });
    }

    let mut boot_loader = Vec::with_capacity(code_size as usize);
    let mut off = code_off as usize;
    let end = (code_off + code_size) as usize;
    while off < end {
        let sector_idx = (off / FOT_BLOCK_SIZE - 1) as u32;
        let sector_key =
            BOOT_KEY ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(boot_crc))) ^ sector_idx;
        boot_loader.extend_from_slice(&lfsr_crypt(
            &boot_page[off..off + FOT_BLOCK_SIZE],
            sector_key,
        ));
        off += FOT_BLOCK_SIZE;
    }
    let loader_crc = crc16_ccitt_false(&boot_loader, CRC16_INIT);
    if loader_crc != boot_crc {
        return Err(FotError::BootLoaderCrcMismatch {
            stored: boot_crc,
            calculated: loader_crc,
        });
    }

    let table_crc = read_u16_le(boot_page, REGION_TABLE_CRC_OFFSET);
    let table_key = REGION_TABLE_KEY ^ (FOT_CRC_KEY_MULTIPLIER.wrapping_mul(u32::from(table_crc)));
    let region_table = lfsr_crypt(
        &boot_page[REGION_TABLE_OFFSET..REGION_TABLE_OFFSET + REGION_TABLE_SIZE],
        table_key,
    );
    let table_crc_calc = crc16_ccitt_false(&region_table, CRC16_INIT);
    if table_crc_calc != table_crc {
        return Err(FotError::RegionTableCrcMismatch {
            stored: table_crc,
            calculated: table_crc_calc,
        });
    }

    let xcod_spec = RegionSpec {
        name: "XCOD",
        magic: [
            b'X' | FOT_TAG_HIGH_BIT,
            b'C' | FOT_TAG_HIGH_BIT,
            b'O' | FOT_TAG_HIGH_BIT,
            b'D' | FOT_TAG_HIGH_BIT,
        ],
        flash_addr: CODE_FLASH_ADDR,
        length: CODE_SIZE,
        hdr_off: CODE_HEADER,
        hdr_size: CODE_HEADER_SIZE,
        key: XCOD_KEY,
        padded_len: CODE_SIZE,
    };
    let xres_spec = RegionSpec {
        name: "XRES",
        magic: [
            b'X' | FOT_TAG_HIGH_BIT,
            b'R' | FOT_TAG_HIGH_BIT,
            b'E' | FOT_TAG_HIGH_BIT,
            b'S' | FOT_TAG_HIGH_BIT,
        ],
        flash_addr: XRES_FLASH_ADDR,
        length: XRES_SIZE,
        hdr_off: XRES_HEADER,
        hdr_size: XRES_HEADER_SIZE,
        key: XRES_KEY,
        padded_len: XRES_SIZE + XRES_PAD_SIZE,
    };

    let (r0, xcod) = unpack_region(container, &region_table, 0, &xcod_spec)?;
    let (r1, xres_padded) = unpack_region(container, &region_table, 1, &xres_spec)?;
    let xres = xres_padded[..XRES_SIZE].to_vec();

    Ok(FotImage {
        fot_sha256,
        rom_product_id,
        boot_tag,
        info_block: boot_page[INFO_BLOCK_OFFSET..INFO_BLOCK_END].to_vec(),
        boot_page: boot_page.to_vec(),
        boot_header,
        boot_loader,
        region_table,
        regions: [r0, r1],
        xcod,
        xres,
        xres_padded,
    })
}

#[allow(clippy::cast_possible_truncation)]
fn unpack_region(
    container: &[u8],
    region_table: &[u8],
    idx: usize,
    spec: &RegionSpec,
) -> Result<(RegionDesc, Vec<u8>), FotError> {
    let base = idx * REGION_ENTRY_SIZE;
    let r_addr = read_u32_le(region_table, base);
    let r_len = read_u32_le(region_table, base + 4) as usize;
    let r_flags = read_u32_le(region_table, base + 8);
    let r_crc = read_u16_le(region_table, base + REGION_ENTRY_CRC_OFFSET);
    let r_idx = region_table[base + REGION_ENTRY_CRC_OFFSET + 2];
    let r_kind = region_table[base + REGION_ENTRY_CRC_OFFSET + 3];

    if r_addr != spec.flash_addr
        || r_len != spec.length
        || r_flags != 0
        || usize::from(r_idx) != idx
        || r_kind != 1
    {
        return Err(FotError::InvalidRegionTableEntry {
            index: idx,
            name: spec.name,
        });
    }

    let sec_hdr = &container[spec.hdr_off..spec.hdr_off + SECTION_HEADER_META_SIZE];
    let h_magic = [sec_hdr[0], sec_hdr[1], sec_hdr[2], sec_hdr[3]];
    let h_size = read_u32_le(sec_hdr, 4) as usize;
    let s_size = read_u32_le(sec_hdr, 8) as usize;
    let first_crc_off = read_u16_le(sec_hdr, 12);
    let s_hdr_crc = read_u16_le(sec_hdr, SECTION_HEADER_CRC_OFFSET);
    if h_magic != spec.magic
        || h_size != spec.hdr_size
        || s_size != spec.length
        || usize::from(first_crc_off) != SECTION_HEADER_META_SIZE
        || crc16_ccitt_false(&sec_hdr[..SECTION_HEADER_CRC_OFFSET], CRC16_INIT) != s_hdr_crc
    {
        return Err(FotError::InvalidSectionHeader {
            name: spec.name,
            offset: spec.hdr_off,
        });
    }

    let data_start = spec.hdr_off + h_size;
    let mut plain = Vec::with_capacity(spec.padded_len);
    let num_sectors = spec.padded_len / FOT_BLOCK_SIZE;
    for sector_idx in 0..num_sectors {
        let sec_crc = read_u16_le(
            container,
            spec.hdr_off + SECTION_HEADER_META_SIZE + 2 * sector_idx,
        );
        let pos = data_start + sector_idx * FOT_BLOCK_SIZE;
        let sector = lfsr_crypt(
            &container[pos..pos + FOT_BLOCK_SIZE],
            spec.key ^ u32::from(sec_crc),
        );
        if sector_idx * FOT_BLOCK_SIZE < spec.length {
            let init = (sector_idx + 1) as u16;
            let calc_sec_crc = crc16_ccitt_false(&sector, init);
            if calc_sec_crc != sec_crc {
                return Err(FotError::SectorCrcMismatch {
                    name: spec.name,
                    sector: sector_idx,
                    stored: sec_crc,
                    calculated: calc_sec_crc,
                });
            }
        }
        plain.extend_from_slice(&sector);
    }

    let agg_calc = crc16_ccitt_false(&plain, CRC16_INIT);
    if agg_calc != r_crc {
        return Err(FotError::AggregateCrcMismatch {
            name: spec.name,
            stored: r_crc,
            calculated: agg_calc,
        });
    }

    let digest = sha256_hex(&plain[..spec.length]);
    let desc = RegionDesc {
        name: spec.name.to_owned(),
        flash_addr: r_addr,
        size: r_len,
        flags: r_flags,
        agg_crc: r_crc,
        index: r_idx,
        kind: r_kind,
        sha256: digest,
    };

    Ok((desc, plain))
}

/// 校验并检查 `.fot` 容器，返回结构化可序列化报告。
///
/// 不允许静默吞掉 `XRES` 目录解析错误：若 `XRES` 目录损坏将直接返回 `Err(FotError::InvalidXres)`。
pub fn inspect_fot(container: &[u8]) -> Result<FotInspection, FotError> {
    let img = unpack_fot(container)?;
    let xres_entries = parse_xres(&img.xres)?;
    let known = known_official_version(&img.fot_sha256).map(str::to_owned);
    Ok(FotInspection {
        size_bytes: container.len(),
        block_count: container.len() / FOT_BLOCK_SIZE,
        fot_sha256: img.fot_sha256,
        known_official_version: known,
        rom_product_id: img.rom_product_id,
        boot_tag: String::from_utf8_lossy(&img.boot_tag).into_owned(),
        integrity_ok: true,
        regions: img.regions.to_vec(),
        boot_header_sha256: sha256_hex(&img.boot_header),
        boot_loader_sha256: sha256_hex(&img.boot_loader),
        info_block_sha256: sha256_hex(&img.info_block),
        region_table_sha256: sha256_hex(&img.region_table),
        boot_page_sha256: sha256_hex(&img.boot_page),
        xres_entry_count: Some(xres_entries.len()),
    })
}
