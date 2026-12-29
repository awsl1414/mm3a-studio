//! Pure Rust Bluetrum `.fot` container parser, verifier, and repacker for MOONDROP MM3A.
//!
//! Zero OS I/O dependencies: operates strictly on byte slices so it compiles cleanly on
//! macOS, Windows, Linux, Android, and iOS.

use std::fmt::Write as _;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// Exact MM3A `.fot` container size (`0xD1400` = `1,674 * 512` bytes).
pub const FOT_SIZE: usize = 857_088;
/// Size of one Bluetrum `.fot` block/sector in bytes.
pub const FOT_BLOCK_SIZE: usize = 512;
/// Exact number of 512-byte blocks in a valid MM3A `.fot` container.
pub const FOT_BLOCKS: usize = 1_674;

/// Verified MM3A Bluetrum ROM Product ID stored at header offset `0x20`.
pub const ROM_PRODUCT_ID: u32 = 0xC6A3_A868;
/// `XCOD` per-sector LFSR base key (`0xCFD86F58 ^ sector_crc`).
pub const XCOD_KEY: u32 = 0xCFD8_6F58;
/// `XRES` per-sector LFSR base key (`0x00000000 ^ sector_crc`).
pub const XRES_KEY: u32 = 0x0000_0000;
/// `boot_header` / `boot_loader` LFSR key (`"LVMG"` LE).
pub const BOOT_KEY: u32 = 0x474D_564C;
/// `region_table` LFSR base key (`"XAPP"` LE).
pub const REGION_TABLE_KEY: u32 = 0x5050_4158;
/// Bluetrum symmetric LFSR polynomial (`0xA3000000`).
pub const LFSR_POLY: u32 = 0xA300_0000;
/// CRC-16/CCITT-FALSE polynomial (`0x1021`).
pub const CRC16_POLY: u16 = 0x1021;
/// Default CRC-16/CCITT-FALSE initial seed (`0xFFFF`).
pub const CRC16_INIT: u16 = 0xFFFF;

pub const CODE_HEADER: usize = 0x00200;
pub const CODE_HEADER_SIZE: usize = 0x00A00;
pub const CODE_START: usize = 0x00C00;
pub const CODE_SIZE: usize = 0x97E00;
pub const CODE_FLASH_ADDR: u32 = 0x0000_2000;

pub const XRES_HEADER: usize = 0x98A00;
pub const XRES_HEADER_SIZE: usize = 0x00400;
pub const XRES_START: usize = 0x98E00;
pub const XRES_SIZE: usize = 0x36E00;
pub const XRES_FLASH_ADDR: u32 = 0x0009_A800;
pub const XRES_BASE_ADDR: u32 = 0x1100_0000;

pub const MIRROR_OFFSET: usize = 0xD0200;
pub const BOOT_OFFSET: usize = 0xD0400;
pub const BOOT_SIZE: usize = 0x01000;
pub const XRES_PAD_SIZE: usize = MIRROR_OFFSET - (XRES_START + XRES_SIZE);

/// `XRES.bin` directory magic (`"ENTR"` with bit 7 set on each byte).
pub const XRES_MAGIC: [u8; 4] = [0xC5, 0xCE, 0xD4, 0xD2];
/// Qualcomm `QCC514Xx` magic present in the mislabeled official `MM3A-1.2.2.bin` file (Errata E-10).
pub const QUALCOMM_APPUHDR5_MAGIC: &[u8; 8] = b"APPUHDR5";

/// Pinned SHA-256 digests of genuine official MM3A `.fot` firmware packages.
pub const KNOWN_OFFICIAL_FOT_HASHES: &[(&str, &str)] = &[
    (
        "5c8d6b458c128f3de7fda964b8f91a9f4489759d2ee28ca1857d99d29c8f7d1c",
        "1.2.3",
    ),
    (
        "e138a9b5a7f9aea9a79e542872b9e8f77f63ae5919195697c497720100b86402",
        "1.2.4",
    ),
    (
        "e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e",
        "1.2.5",
    ),
];

#[allow(clippy::cast_possible_truncation)]
const fn build_lfsr_table() -> [u32; 256] {
    let mut table = [0_u32; 256];
    let mut byte = 0_usize;
    while byte < 256 {
        let mut val = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            val = (val >> 1) ^ if (val & 1) != 0 { LFSR_POLY } else { 0 };
            bit += 1;
        }
        table[byte] = val;
        byte += 1;
    }
    table
}

const LFSR_TABLE: [u32; 256] = build_lfsr_table();

/// Errors returned while parsing, inspecting, or repacking a `.fot` container.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FotError {
    #[error(
        "rejected mislabeled Qualcomm APPUHDR5 image ({size} bytes; Errata E-10: official 1.2.2 .bin is NOT a Bluetrum MM3A .fot)"
    )]
    MislabeledQualcommImage { size: usize },

    #[error("unexpected .fot container size {actual} bytes (expected exactly {expected} bytes)")]
    InvalidSize { actual: usize, expected: usize },

    #[error("invalid FOT magic bytes {actual:02X?} (expected `FOT\\0`)")]
    InvalidMagic { actual: [u8; 4] },

    #[error("invalid ROM Product ID 0x{actual:08X} (expected MM3A 0x{expected:08X})")]
    InvalidProductId { actual: u32, expected: u32 },

    #[error("FOT header (0x000..0x1FF) does not match mirror (0xD0200..0xD03FF)")]
    HeaderMirrorMismatch,

    #[error("FOT header CRC mismatch: stored=0x{stored:04X}, calculated=0x{calculated:04X}")]
    HeaderCrcMismatch { stored: u16, calculated: u16 },

    #[error("INFO 4xCRC tuple mismatch: stored={stored:?}, calculated={calculated:?}")]
    InfoCrcMismatch {
        stored: [u16; 4],
        calculated: [u16; 4],
    },

    #[error("unexpected boot header build tag {actual:02X?} (expected `QUEN`)")]
    InvalidBootTag { actual: [u8; 4] },

    #[error("boot header CRC mismatch: stored=0x{stored:04X}, calculated=0x{calculated:04X}")]
    BootHeaderCrcMismatch { stored: u16, calculated: u16 },

    #[error("unexpected bootstrap layout: offset={offset}, size={size} (expected 1024, 3072)")]
    InvalidBootstrapLayout { offset: u32, size: u32 },

    #[error("boot loader CRC mismatch: stored=0x{stored:04X}, calculated=0x{calculated:04X}")]
    BootLoaderCrcMismatch { stored: u16, calculated: u16 },

    #[error("boot region table CRC mismatch: stored=0x{stored:04X}, calculated=0x{calculated:04X}")]
    RegionTableCrcMismatch { stored: u16, calculated: u16 },

    #[error("unexpected region table entry {index} for {name}")]
    InvalidRegionTableEntry { index: usize, name: &'static str },

    #[error("invalid {name} section header at offset 0x{offset:X}")]
    InvalidSectionHeader { name: &'static str, offset: usize },

    #[error(
        "{name} sector {sector} CRC mismatch: stored=0x{stored:04X}, calculated=0x{calculated:04X}"
    )]
    SectorCrcMismatch {
        name: &'static str,
        sector: usize,
        stored: u16,
        calculated: u16,
    },

    #[error("{name} aggregate CRC mismatch: stored=0x{stored:04X}, calculated=0x{calculated:04X}")]
    AggregateCrcMismatch {
        name: &'static str,
        stored: u16,
        calculated: u16,
    },

    #[error("invalid replacement {name} size {actual} bytes (expected {expected} bytes)")]
    InvalidReplacementSize {
        name: &'static str,
        actual: usize,
        expected: usize,
    },

    #[error("invalid XRES directory: {reason}")]
    InvalidXres { reason: String },

    #[error("repack self-verification failed: {reason}")]
    RepackVerificationFailed { reason: &'static str },
}

/// Metadata describing one region (`XCOD` or `XRES`) inside a `.fot` container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RegionDesc {
    pub name: String,
    pub flash_addr: u32,
    pub size: usize,
    pub flags: u32,
    pub agg_crc: u16,
    pub index: u8,
    pub kind: u8,
    pub sha256: String,
}

/// Serialized inspection report produced by `inspect_fot` and `mm3a-cli fot inspect --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FotInspection {
    pub size_bytes: usize,
    pub block_count: usize,
    pub fot_sha256: String,
    pub known_official_version: Option<String>,
    pub rom_product_id: u32,
    pub boot_tag: String,
    pub integrity_ok: bool,
    pub regions: Vec<RegionDesc>,
    pub boot_header_sha256: String,
    pub boot_loader_sha256: String,
    pub info_block_sha256: String,
    pub region_table_sha256: String,
    pub boot_page_sha256: String,
    pub xres_entry_count: Option<usize>,
}

/// Decrypted `.fot` container image with all verified sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FotImage {
    pub fot_sha256: String,
    pub rom_product_id: u32,
    pub boot_tag: [u8; 4],
    pub info_block: Vec<u8>,
    pub boot_page: Vec<u8>,
    pub boot_header: Vec<u8>,
    pub boot_loader: Vec<u8>,
    pub region_table: Vec<u8>,
    pub regions: [RegionDesc; 2],
    pub xcod: Vec<u8>,
    pub xres: Vec<u8>,
    pub xres_padded: Vec<u8>,
}

/// Single entry inside a decrypted `XRES.bin` resource archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct XresEntry {
    pub index: usize,
    pub name: String,
    pub flash_addr: u32,
    pub offset: usize,
    pub size: usize,
    pub magic_hex: String,
}

/// Computes CRC-16/CCITT-FALSE (`poly = 0x1021`, matching Python `binascii.crc_hqx`).
pub fn crc16_ccitt_false(data: &[u8], init: u16) -> u16 {
    let mut crc = init;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ CRC16_POLY;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Symmetric Bluetrum byte-wise LFSR stream cipher (`poly = 0xA3000000`).
pub fn lfsr_crypt(data: &[u8], key: u32) -> Vec<u8> {
    let mut out = data.to_vec();
    lfsr_crypt_in_place(&mut out, key);
    out
}

/// Applies the symmetric Bluetrum LFSR stream cipher in place.
pub fn lfsr_crypt_in_place(buf: &mut [u8], key: u32) {
    let mut state = key;
    for byte in buf {
        let low = (state & 0xFF) as u8;
        *byte ^= low;
        state = (state >> 8) ^ LFSR_TABLE[usize::from(low)];
    }
}

/// Computes lowercase hex SHA-256 digest for any byte slice.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn read_u16_le(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([buf[offset], buf[offset + 1]])
}

fn read_u32_le(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

fn write_u16_le(buf: &mut [u8], offset: usize, val: u16) {
    buf[offset..offset + 2].copy_from_slice(&val.to_le_bytes());
}

/// Looks up whether a `.fot` SHA-256 matches one of the pinned official MM3A releases.
pub fn known_official_version(sha256: &str) -> Option<&'static str> {
    KNOWN_OFFICIAL_FOT_HASHES
        .iter()
        .find(|(hash, _)| hash.eq_ignore_ascii_case(sha256))
        .map(|(_, ver)| *ver)
}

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

/// Validates every header, mirror, ROM product ID, LFSR sector, and CRC inside a `.fot` container
/// and returns all decrypted regions.
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
pub fn unpack_fot(container: &[u8]) -> Result<FotImage, FotError> {
    // Reject the mislabeled official 1.2.2 Qualcomm QCC514Xx image explicitly (Errata E-10).
    if container.len() >= QUALCOMM_APPUHDR5_MAGIC.len()
        && &container[..QUALCOMM_APPUHDR5_MAGIC.len()] == QUALCOMM_APPUHDR5_MAGIC
    {
        return Err(FotError::MislabeledQualcommImage {
            size: container.len(),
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

    let rom_product_id = read_u32_le(container, 0x20);
    if rom_product_id != ROM_PRODUCT_ID {
        return Err(FotError::InvalidProductId {
            actual: rom_product_id,
            expected: ROM_PRODUCT_ID,
        });
    }

    if container[..512] != container[MIRROR_OFFSET..BOOT_OFFSET] {
        return Err(FotError::HeaderMirrorMismatch);
    }

    let hdr_crc_stored = read_u16_le(container, 0xFE);
    let hdr_crc_calc = crc16_ccitt_false(&container[..0xFE], CRC16_INIT);
    if hdr_crc_stored != hdr_crc_calc {
        return Err(FotError::HeaderCrcMismatch {
            stored: hdr_crc_stored,
            calculated: hdr_crc_calc,
        });
    }

    let boot_page = &container[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE];
    let expected_crcs = [
        crc16_ccitt_false(&boot_page[..512], CRC16_INIT),
        crc16_ccitt_false(&boot_page[512..1024], CRC16_INIT),
        crc16_ccitt_false(&container[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT),
        crc16_ccitt_false(boot_page, CRC16_INIT),
    ];
    let stored_crcs = [
        read_u16_le(container, 0x38),
        read_u16_le(container, 0x3A),
        read_u16_le(container, 0x3C),
        read_u16_le(container, 0x3E),
    ];
    if stored_crcs != expected_crcs {
        return Err(FotError::InfoCrcMismatch {
            stored: stored_crcs,
            calculated: expected_crcs,
        });
    }

    let boot_header = lfsr_crypt(&boot_page[..64], BOOT_KEY);
    let boot_tag = [
        boot_header[4],
        boot_header[5],
        boot_header[6],
        boot_header[7],
    ];
    if &boot_tag != b"QUEN" {
        return Err(FotError::InvalidBootTag { actual: boot_tag });
    }
    let bh_crc_stored = read_u16_le(&boot_header, 62);
    let bh_crc_calc = crc16_ccitt_false(&boot_header[..62], CRC16_INIT);
    if bh_crc_stored != bh_crc_calc {
        return Err(FotError::BootHeaderCrcMismatch {
            stored: bh_crc_stored,
            calculated: bh_crc_calc,
        });
    }

    let code_off = read_u32_le(&boot_header, 20);
    let code_size = read_u32_le(&boot_header, 24);
    let boot_crc = read_u16_le(&boot_header, 28);
    if (code_off, code_size) != (1024, 3072) {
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
            BOOT_KEY ^ (0x0001_0001_u32.wrapping_mul(u32::from(boot_crc))) ^ sector_idx;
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

    let table_crc = read_u16_le(boot_page, 0x80);
    let table_key = REGION_TABLE_KEY ^ (0x0001_0001_u32.wrapping_mul(u32::from(table_crc)));
    let region_table = lfsr_crypt(&boot_page[0x40..0x80], table_key);
    let table_crc_calc = crc16_ccitt_false(&region_table, CRC16_INIT);
    if table_crc_calc != table_crc {
        return Err(FotError::RegionTableCrcMismatch {
            stored: table_crc,
            calculated: table_crc_calc,
        });
    }

    let specs = [
        RegionSpec {
            name: "XCOD",
            magic: [b'X' | 0x80, b'C' | 0x80, b'O' | 0x80, b'D' | 0x80],
            flash_addr: CODE_FLASH_ADDR,
            length: CODE_SIZE,
            hdr_off: CODE_HEADER,
            hdr_size: CODE_HEADER_SIZE,
            key: XCOD_KEY,
            padded_len: CODE_SIZE,
        },
        RegionSpec {
            name: "XRES",
            magic: [b'X' | 0x80, b'R' | 0x80, b'E' | 0x80, b'S' | 0x80],
            flash_addr: XRES_FLASH_ADDR,
            length: XRES_SIZE,
            hdr_off: XRES_HEADER,
            hdr_size: XRES_HEADER_SIZE,
            key: XRES_KEY,
            padded_len: XRES_SIZE + XRES_PAD_SIZE,
        },
    ];

    let mut regions_vec = Vec::with_capacity(2);
    let mut xcod = Vec::new();
    let mut xres = Vec::new();
    let mut xres_padded = Vec::new();

    for (idx, spec) in specs.iter().enumerate() {
        let base = idx * 16;
        let r_addr = read_u32_le(&region_table, base);
        let r_len = read_u32_le(&region_table, base + 4) as usize;
        let r_flags = read_u32_le(&region_table, base + 8);
        let r_crc = read_u16_le(&region_table, base + 12);
        let r_idx = region_table[base + 14];
        let r_kind = region_table[base + 15];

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

        let sec_hdr = &container[spec.hdr_off..spec.hdr_off + 16];
        let h_magic = [sec_hdr[0], sec_hdr[1], sec_hdr[2], sec_hdr[3]];
        let h_size = read_u32_le(sec_hdr, 4) as usize;
        let s_size = read_u32_le(sec_hdr, 8) as usize;
        let first_crc_off = read_u16_le(sec_hdr, 12);
        let s_hdr_crc = read_u16_le(sec_hdr, 14);
        if h_magic != spec.magic
            || h_size != spec.hdr_size
            || s_size != spec.length
            || first_crc_off != 16
            || crc16_ccitt_false(&sec_hdr[..14], CRC16_INIT) != s_hdr_crc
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
            let sec_crc = read_u16_le(container, spec.hdr_off + 16 + 2 * sector_idx);
            let pos = data_start + sector_idx * FOT_BLOCK_SIZE;
            let sector = lfsr_crypt(
                &container[pos..pos + FOT_BLOCK_SIZE],
                spec.key ^ u32::from(sec_crc),
            );
            if sector_idx * FOT_BLOCK_SIZE < spec.length {
                #[allow(clippy::cast_possible_truncation)]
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

        let section_sha = if spec.name == "XRES" {
            let trimmed = plain[..spec.length].to_vec();
            let digest = sha256_hex(&trimmed);
            xres = trimmed;
            xres_padded = plain;
            digest
        } else {
            let digest = sha256_hex(&plain);
            xcod = plain;
            digest
        };

        regions_vec.push(RegionDesc {
            name: spec.name.to_owned(),
            flash_addr: r_addr,
            size: r_len,
            flags: r_flags,
            agg_crc: r_crc,
            index: r_idx,
            kind: r_kind,
            sha256: section_sha,
        });
    }

    let [r0, r1]: [RegionDesc; 2] = regions_vec
        .try_into()
        .expect("always parses exactly two regions");

    Ok(FotImage {
        fot_sha256: sha256_hex(container),
        rom_product_id,
        boot_tag,
        info_block: boot_page[0x100..0x23D].to_vec(),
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

/// Validates and inspects a `.fot` container, returning a structured serializable report.
pub fn inspect_fot(container: &[u8]) -> Result<FotInspection, FotError> {
    let img = unpack_fot(container)?;
    let xres_entry_count = parse_xres(&img.xres).ok().map(|entries| entries.len());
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
        xres_entry_count,
    })
}

/// Rebuilds a valid MM3A `.fot` container from `stock_fot`, replacing `XCOD` (and optionally `XRES`),
/// then runs full self-verification before returning.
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

    // 1. Re-encrypt XCOD sectors and update per-sector CRCs.
    let xcod_sectors = CODE_SIZE / FOT_BLOCK_SIZE;
    for i in 0..xcod_sectors {
        let sector = &new_xcod[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
        #[allow(clippy::cast_possible_truncation)]
        let sec_crc = crc16_ccitt_false(sector, (i + 1) as u16);
        write_u16_le(&mut out, CODE_HEADER + 16 + 2 * i, sec_crc);
        let encrypted = lfsr_crypt(sector, XCOD_KEY ^ u32::from(sec_crc));
        let pos = CODE_START + i * FOT_BLOCK_SIZE;
        out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&encrypted);
    }

    // 2. Update region table aggregate CRCs (and re-encrypt XRES if replaced).
    let mut table = parsed.region_table;
    write_u16_le(&mut table, 12, crc16_ccitt_false(new_xcod, CRC16_INIT));

    if let Some(xres_bytes) = new_xres {
        let xres_sectors = XRES_SIZE / FOT_BLOCK_SIZE;
        for i in 0..xres_sectors {
            let sector = &xres_bytes[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
            #[allow(clippy::cast_possible_truncation)]
            let sec_crc = crc16_ccitt_false(sector, (i + 1) as u16);
            write_u16_le(&mut out, XRES_HEADER + 16 + 2 * i, sec_crc);
            let encrypted = lfsr_crypt(sector, XRES_KEY ^ u32::from(sec_crc));
            let pos = XRES_START + i * FOT_BLOCK_SIZE;
            out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&encrypted);
        }
        let zero_sector = [0_u8; FOT_BLOCK_SIZE];
        let total_xres_sectors = (XRES_SIZE + XRES_PAD_SIZE) / FOT_BLOCK_SIZE;
        for pad_idx in xres_sectors..total_xres_sectors {
            let pad_crc = read_u16_le(&out, XRES_HEADER + 16 + 2 * pad_idx);
            let encrypted = lfsr_crypt(&zero_sector, XRES_KEY ^ u32::from(pad_crc));
            let pos = XRES_START + pad_idx * FOT_BLOCK_SIZE;
            out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&encrypted);
        }
        let mut padded = Vec::with_capacity(XRES_SIZE + XRES_PAD_SIZE);
        padded.extend_from_slice(xres_bytes);
        padded.resize(XRES_SIZE + XRES_PAD_SIZE, 0);
        write_u16_le(&mut table, 16 + 12, crc16_ccitt_false(&padded, CRC16_INIT));
    }

    // 3. Re-encrypt region table and update boot page + INFO 4xCRC + header CRC + mirror.
    let table_crc = crc16_ccitt_false(&table, CRC16_INIT);
    let table_key = REGION_TABLE_KEY ^ (0x0001_0001_u32.wrapping_mul(u32::from(table_crc)));
    let enc_table = lfsr_crypt(&table, table_key);
    out[BOOT_OFFSET + 0x40..BOOT_OFFSET + 0x80].copy_from_slice(&enc_table);
    write_u16_le(&mut out, BOOT_OFFSET + 0x80, table_crc);

    let boot_crc_0 = crc16_ccitt_false(&out[BOOT_OFFSET..BOOT_OFFSET + 512], CRC16_INIT);
    let boot_crc_1 = crc16_ccitt_false(&out[BOOT_OFFSET + 512..BOOT_OFFSET + 1024], CRC16_INIT);
    let body_crc = crc16_ccitt_false(&out[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT);
    let boot_all_crc = crc16_ccitt_false(&out[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE], CRC16_INIT);
    write_u16_le(&mut out, 0x38, boot_crc_0);
    write_u16_le(&mut out, 0x3A, boot_crc_1);
    write_u16_le(&mut out, 0x3C, body_crc);
    write_u16_le(&mut out, 0x3E, boot_all_crc);

    let hdr_crc = crc16_ccitt_false(&out[..0xFE], CRC16_INIT);
    write_u16_le(&mut out, 0xFE, hdr_crc);
    let hdr_copy = out[..512].to_vec();
    out[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&hdr_copy);

    // Full integrity cascade self-verification.
    let verified = unpack_fot(&out)?;
    if verified.xcod != new_xcod {
        return Err(FotError::RepackVerificationFailed {
            reason: "decoded XCOD mismatch after repack",
        });
    }
    if let Some(expected_xres) = new_xres
        && verified.xres != expected_xres
    {
        return Err(FotError::RepackVerificationFailed {
            reason: "decoded XRES mismatch after repack",
        });
    }

    Ok(out)
}

/// Parses all directory records from a decrypted `XRES.bin` archive.
pub fn parse_xres(xres: &[u8]) -> Result<Vec<XresEntry>, FotError> {
    if xres.len() < 0x20 || xres[..4] != XRES_MAGIC {
        return Err(FotError::InvalidXres {
            reason: "invalid XRES magic (expected C5 CE D4 D2)".to_owned(),
        });
    }
    let count = read_u32_le(xres, 0x1C) as usize;
    let dir_end = 0x20_usize.saturating_add(count.saturating_mul(32));
    if dir_end > xres.len() {
        return Err(FotError::InvalidXres {
            reason: format!("directory truncated: count={count}, len={}", xres.len()),
        });
    }

    let mut entries = Vec::with_capacity(count);
    for idx in 0..count {
        let rec = &xres[0x20 + idx * 32..0x20 + (idx + 1) * 32];
        let raw_name = &rec[..24];
        let nul = raw_name.iter().position(|&b| b == 0).unwrap_or(24);
        let name = String::from_utf8_lossy(&raw_name[..nul]).into_owned();
        let flash_addr = read_u32_le(rec, 24);
        let size = read_u32_le(rec, 28) as usize;
        if flash_addr < XRES_BASE_ADDR {
            return Err(FotError::InvalidXres {
                reason: format!("entry {idx} ({name}) has flash_addr below 0x11000000"),
            });
        }
        let offset = (flash_addr - XRES_BASE_ADDR) as usize;
        if offset.saturating_add(size) > xres.len() {
            return Err(FotError::InvalidXres {
                reason: format!("entry {idx} ({name}) out of bounds"),
            });
        }
        let magic_len = size.min(8);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a valid synthetic 857,088-byte `.fot` container for offline unit testing.
    #[allow(clippy::too_many_lines)]
    fn build_synthetic_fot(xcod_plain: &[u8], xres_plain: &[u8]) -> Vec<u8> {
        assert_eq!(xcod_plain.len(), CODE_SIZE);
        assert_eq!(xres_plain.len(), XRES_SIZE);

        let mut out = vec![0_u8; FOT_SIZE];
        out[..4].copy_from_slice(b"FOT\0");
        out[0x20..0x24].copy_from_slice(&ROM_PRODUCT_ID.to_le_bytes());

        // Write XCOD section header + encrypted sectors
        let mut xcod_hdr = [0_u8; 16];
        xcod_hdr[0..4].copy_from_slice(&[b'X' | 0x80, b'C' | 0x80, b'O' | 0x80, b'D' | 0x80]);
        #[allow(clippy::cast_possible_truncation)]
        {
            xcod_hdr[4..8].copy_from_slice(&(CODE_HEADER_SIZE as u32).to_le_bytes());
            xcod_hdr[8..12].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
        }
        xcod_hdr[12..14].copy_from_slice(&16_u16.to_le_bytes());
        let xcod_hdr_crc = crc16_ccitt_false(&xcod_hdr[..14], CRC16_INIT);
        xcod_hdr[14..16].copy_from_slice(&xcod_hdr_crc.to_le_bytes());
        out[CODE_HEADER..CODE_HEADER + 16].copy_from_slice(&xcod_hdr);

        for i in 0..(CODE_SIZE / FOT_BLOCK_SIZE) {
            let sec = &xcod_plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
            #[allow(clippy::cast_possible_truncation)]
            let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
            write_u16_le(&mut out, CODE_HEADER + 16 + 2 * i, sec_crc);
            let enc = lfsr_crypt(sec, XCOD_KEY ^ u32::from(sec_crc));
            let pos = CODE_START + i * FOT_BLOCK_SIZE;
            out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
        }

        // Write XRES section header + encrypted sectors + 3 zero-pad sectors
        let mut xres_hdr = [0_u8; 16];
        xres_hdr[0..4].copy_from_slice(&[b'X' | 0x80, b'R' | 0x80, b'E' | 0x80, b'S' | 0x80]);
        #[allow(clippy::cast_possible_truncation)]
        {
            xres_hdr[4..8].copy_from_slice(&(XRES_HEADER_SIZE as u32).to_le_bytes());
            xres_hdr[8..12].copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
        }
        xres_hdr[12..14].copy_from_slice(&16_u16.to_le_bytes());
        let xres_hdr_crc = crc16_ccitt_false(&xres_hdr[..14], CRC16_INIT);
        xres_hdr[14..16].copy_from_slice(&xres_hdr_crc.to_le_bytes());
        out[XRES_HEADER..XRES_HEADER + 16].copy_from_slice(&xres_hdr);

        for i in 0..(XRES_SIZE / FOT_BLOCK_SIZE) {
            let sec = &xres_plain[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
            #[allow(clippy::cast_possible_truncation)]
            let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
            write_u16_le(&mut out, XRES_HEADER + 16 + 2 * i, sec_crc);
            let enc = lfsr_crypt(sec, XRES_KEY ^ u32::from(sec_crc));
            let pos = XRES_START + i * FOT_BLOCK_SIZE;
            out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
        }
        let zero_sector = [0_u8; FOT_BLOCK_SIZE];
        for pad_idx in (XRES_SIZE / FOT_BLOCK_SIZE)..((XRES_SIZE + XRES_PAD_SIZE) / FOT_BLOCK_SIZE)
        {
            let enc = lfsr_crypt(&zero_sector, XRES_KEY);
            let pos = XRES_START + pad_idx * FOT_BLOCK_SIZE;
            out[pos..pos + FOT_BLOCK_SIZE].copy_from_slice(&enc);
        }

        // Build boot_page (boot_header + region_table + boot_loader)
        let mut boot_page = vec![0_u8; BOOT_SIZE];
        let loader_plain = vec![0x42_u8; 3072];
        let boot_crc = crc16_ccitt_false(&loader_plain, CRC16_INIT);

        let mut boot_header = [0_u8; 64];
        boot_header[4..8].copy_from_slice(b"QUEN");
        boot_header[20..24].copy_from_slice(&1024_u32.to_le_bytes());
        boot_header[24..28].copy_from_slice(&3072_u32.to_le_bytes());
        boot_header[28..30].copy_from_slice(&boot_crc.to_le_bytes());
        let bh_crc = crc16_ccitt_false(&boot_header[..62], CRC16_INIT);
        boot_header[62..64].copy_from_slice(&bh_crc.to_le_bytes());
        boot_page[..64].copy_from_slice(&lfsr_crypt(&boot_header, BOOT_KEY));

        let mut xres_padded = Vec::with_capacity(XRES_SIZE + XRES_PAD_SIZE);
        xres_padded.extend_from_slice(xres_plain);
        xres_padded.resize(XRES_SIZE + XRES_PAD_SIZE, 0);

        let mut region_table = [0_u8; 64];
        // Entry 0: XCOD
        #[allow(clippy::cast_possible_truncation)]
        {
            region_table[0..4].copy_from_slice(&CODE_FLASH_ADDR.to_le_bytes());
            region_table[4..8].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
            write_u16_le(
                &mut region_table,
                12,
                crc16_ccitt_false(xcod_plain, CRC16_INIT),
            );
            region_table[14] = 0;
            region_table[15] = 1;
            // Entry 1: XRES
            region_table[16..20].copy_from_slice(&XRES_FLASH_ADDR.to_le_bytes());
            region_table[20..24].copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
            write_u16_le(
                &mut region_table,
                16 + 12,
                crc16_ccitt_false(&xres_padded, CRC16_INIT),
            );
            region_table[16 + 14] = 1;
            region_table[16 + 15] = 1;
        }

        let table_crc = crc16_ccitt_false(&region_table, CRC16_INIT);
        let table_key = REGION_TABLE_KEY ^ (0x0001_0001_u32.wrapping_mul(u32::from(table_crc)));
        boot_page[0x40..0x80].copy_from_slice(&lfsr_crypt(&region_table, table_key));
        write_u16_le(&mut boot_page, 0x80, table_crc);

        #[allow(clippy::cast_possible_truncation)]
        for chunk_idx in 0..6 {
            let off = 1024 + chunk_idx * FOT_BLOCK_SIZE;
            let sector_key = BOOT_KEY
                ^ (0x0001_0001_u32.wrapping_mul(u32::from(boot_crc)))
                ^ ((off / 512 - 1) as u32);
            let enc = lfsr_crypt(
                &loader_plain[chunk_idx * FOT_BLOCK_SIZE..(chunk_idx + 1) * FOT_BLOCK_SIZE],
                sector_key,
            );
            boot_page[off..off + FOT_BLOCK_SIZE].copy_from_slice(&enc);
        }

        out[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE].copy_from_slice(&boot_page);

        write_u16_le(
            &mut out,
            0x38,
            crc16_ccitt_false(&boot_page[..512], CRC16_INIT),
        );
        write_u16_le(
            &mut out,
            0x3A,
            crc16_ccitt_false(&boot_page[512..1024], CRC16_INIT),
        );
        let body_crc = crc16_ccitt_false(&out[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT);
        write_u16_le(&mut out, 0x3C, body_crc);
        write_u16_le(&mut out, 0x3E, crc16_ccitt_false(&boot_page, CRC16_INIT));
        let hdr_crc = crc16_ccitt_false(&out[..0xFE], CRC16_INIT);
        write_u16_le(&mut out, 0xFE, hdr_crc);

        let hdr = out[..512].to_vec();
        out[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&hdr);
        out
    }

    #[test]
    fn crc16_ccitt_false_standard_check_vector() {
        // Standard CRC-16/CCITT-FALSE check value for ASCII "123456789" is 0x29B1.
        assert_eq!(crc16_ccitt_false(b"123456789", 0xFFFF), 0x29B1);
        assert_eq!(crc16_ccitt_false(b"", 0xFFFF), 0xFFFF);
    }

    #[test]
    fn lfsr_stream_cipher_is_symmetric() {
        let plain: Vec<u8> = (0_u8..=255).collect();
        let enc = lfsr_crypt(&plain, XCOD_KEY ^ 0x1234);
        assert_ne!(enc, plain);
        let dec = lfsr_crypt(&enc, XCOD_KEY ^ 0x1234);
        assert_eq!(dec, plain);
    }

    #[test]
    fn rejects_mislabeled_qualcomm_122_and_wrong_product_id() {
        let mut fake_122 = vec![0_u8; 1_701_412];
        fake_122[..8].copy_from_slice(QUALCOMM_APPUHDR5_MAGIC);
        assert!(matches!(
            inspect_fot(&fake_122),
            Err(FotError::MislabeledQualcommImage { size: 1_701_412 })
        ));

        let mut wrong_size = vec![0_u8; 1024];
        wrong_size[..4].copy_from_slice(b"FOT\0");
        assert!(matches!(
            inspect_fot(&wrong_size),
            Err(FotError::InvalidSize {
                actual: 1024,
                expected: FOT_SIZE
            })
        ));

        let mut wrong_pid = build_synthetic_fot(&vec![0x11; CODE_SIZE], &vec![0x22; XRES_SIZE]);
        wrong_pid[0x20..0x24].copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
        assert!(matches!(
            inspect_fot(&wrong_pid),
            Err(FotError::InvalidProductId {
                actual: 0xDEAD_BEEF,
                expected: ROM_PRODUCT_ID
            })
        ));
    }

    #[test]
    fn synthetic_fot_unpack_inspect_and_repack_roundtrip() {
        let xcod_v1 = vec![0xA5_u8; CODE_SIZE];
        let mut xres_v1 = vec![0x00_u8; XRES_SIZE];
        xres_v1[..4].copy_from_slice(&XRES_MAGIC);
        xres_v1[0x1C..0x20].copy_from_slice(&0_u32.to_le_bytes());

        let stock_fot = build_synthetic_fot(&xcod_v1, &xres_v1);
        let info = inspect_fot(&stock_fot).unwrap();
        assert_eq!(info.size_bytes, FOT_SIZE);
        assert_eq!(info.block_count, FOT_BLOCKS);
        assert_eq!(info.rom_product_id, ROM_PRODUCT_ID);
        assert_eq!(info.boot_tag, "QUEN");
        assert!(info.integrity_ok);
        assert_eq!(info.xres_entry_count, Some(0));

        // Identical repack is byte-for-byte identical.
        let same = repack_fot(&stock_fot, &xcod_v1, Some(&xres_v1)).unwrap();
        assert_eq!(same, stock_fot);

        // Patched XCOD repacks cleanly and verifies.
        let mut xcod_v2 = xcod_v1;
        xcod_v2[0x0C58A] = 0xD0;
        let patched_fot = repack_fot(&stock_fot, &xcod_v2, None).unwrap();
        assert_ne!(patched_fot, stock_fot);
        let unpacked = unpack_fot(&patched_fot).unwrap();
        assert_eq!(unpacked.xcod[0x0C58A], 0xD0);

        // Corrupting 1 encrypted XCOD byte must fail sector CRC.
        let mut corrupted = patched_fot;
        corrupted[CODE_START + 123] ^= 0x01;
        assert!(matches!(
            unpack_fot(&corrupted),
            Err(FotError::InfoCrcMismatch { .. })
        ));
    }
}
