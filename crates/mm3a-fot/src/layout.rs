//! Bluetrum `.fot` 容器布局常量、数据结构与错误类型定义。
//!
//! 容器总大小与 ROM Product ID 直接复用 `mm3a-protocol::constants` 单一真相源。

pub use mm3a_protocol::constants::{FOT_BLOCK_SIZE, FOT_BLOCKS, FOT_SIZE, ROM_PRODUCT_ID};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// `XCOD` 按扇区 `LFSR` 基密钥（`0xCFD86F58 ^ sector_crc`）。
pub const XCOD_KEY: u32 = 0xCFD8_6F58;
/// `XRES` 按扇区 `LFSR` 基密钥（`0x00000000 ^ sector_crc`）。
pub const XRES_KEY: u32 = 0x0000_0000;
/// `boot_header` 与 `boot_loader` 的 `LFSR` 密钥（小端 `"LVMG"`）。
pub const BOOT_KEY: u32 = 0x474D_564C;
/// `region_table` 的 `LFSR` 基密钥（小端 `"XAPP"`）。
pub const REGION_TABLE_KEY: u32 = 0x5050_4158;
/// Bluetrum 对称 `LFSR` 多项式（`0xA3000000`）。
pub const LFSR_POLY: u32 = 0xA300_0000;
/// `CRC-16/CCITT-FALSE` 多项式（`0x1021`）。
pub const CRC16_POLY: u16 = 0x1021;
/// `CRC-16/CCITT-FALSE` 默认初值（`0xFFFF`）。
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

/// FOT 头部中 ROM Product ID 偏移（`0x20..0x24`）。
pub const FOT_ROM_PRODUCT_ID_OFFSET: usize = 0x20;
/// FOT 头部中 INFO 四元 CRC-16 起始偏移（`0x38..0x40`）。
pub const FOT_INFO_CRC_OFFSET: usize = 0x38;
/// FOT 头部 CRC-16 偏移（覆盖 `0x00..0xFE`）。
pub const FOT_HEADER_CRC_OFFSET: usize = 0xFE;
/// `boot_loader` 与 `region_table` 扇区密钥派生的双倍 CRC 乘数（`crc | (crc << 16)`）。
pub const FOT_CRC_KEY_MULTIPLIER: u32 = 0x0001_0001;

/// Boot 页头部（`boot_header`）精确长度（字节）。
pub const BOOT_HEADER_SIZE: usize = 64;
/// `boot_header` 末尾 CRC-16 偏移（覆盖前 62 字节）。
pub const BOOT_HEADER_CRC_OFFSET: usize = 62;
/// `boot_header` 中引导代码偏移字段位置。
pub const BOOT_HDR_CODE_OFF_OFFSET: usize = 20;
/// `boot_header` 中引导代码大小字段位置。
pub const BOOT_HDR_CODE_SIZE_OFFSET: usize = 24;
/// `boot_header` 中引导代码 CRC-16 字段位置。
pub const BOOT_HDR_CRC_OFFSET: usize = 28;
/// `boot_page` 内 `boot_loader` 起始偏移（字节）。
pub const BOOT_LOADER_OFFSET: usize = 1024;
/// `boot_page` 内 `boot_loader` 精确长度（字节，6 个 512 B 扇区）。
pub const BOOT_LOADER_SIZE: usize = 3072;

/// `boot_page` 内 `region_table` 起始偏移（`0x40..0x80`）。
pub const REGION_TABLE_OFFSET: usize = 0x40;
/// `region_table` 精确长度（字节）。
pub const REGION_TABLE_SIZE: usize = 0x40;
/// `boot_page` 内 `region_table` CRC-16 偏移。
pub const REGION_TABLE_CRC_OFFSET: usize = 0x80;
/// `boot_page` 内 `info_block` 起始偏移。
pub const INFO_BLOCK_OFFSET: usize = 0x100;
/// `boot_page` 内 `info_block` 结束偏移（不含）。
pub const INFO_BLOCK_END: usize = 0x23D;

/// Bluetrum 分区魔数字符最高位掩码（`XCOD` / `XRES` 每字节置位 `0x80`）。
pub const FOT_TAG_HIGH_BIT: u8 = 0x80;
/// `region_table` 单条分区记录长度（字节）。
pub const REGION_ENTRY_SIZE: usize = 16;
/// `region_table` 单条分区记录中聚合 CRC-16 偏移。
pub const REGION_ENTRY_CRC_OFFSET: usize = 12;
/// `XCOD`/`XRES` 段头固定元数据长度（扇区 CRC 表紧随其后）。
pub const SECTION_HEADER_META_SIZE: usize = 16;
/// `XCOD`/`XRES` 段头自身 CRC-16 偏移（覆盖前 14 字节）。
pub const SECTION_HEADER_CRC_OFFSET: usize = 14;

/// `XRES.bin` 资源归档目录头长度（字节）。
pub const XRES_DIR_HEADER_SIZE: usize = 0x20;
/// `XRES.bin` 目录头中条目计数（`u32 LE`）偏移。
pub const XRES_ENTRY_COUNT_OFFSET: usize = 0x1C;
/// `XRES.bin` 单条目录项长度（字节）。
pub const XRES_ENTRY_SIZE: usize = 32;
/// `XRES.bin` 单条目录项中名称字段长度（字节，零填充）。
pub const XRES_ENTRY_NAME_LEN: usize = 24;
/// `XRES.bin` 单条目录项中 Flash 地址字段（`u32 LE`）偏移。
pub const XRES_ENTRY_ADDR_OFFSET: usize = XRES_ENTRY_NAME_LEN;
/// `XRES.bin` 单条目录项中数据长度（`u32 LE`）偏移。
pub const XRES_ENTRY_SIZE_OFFSET: usize = 28;
/// `XRES.bin` 条目检查报告中魔数预览最大字节数。
pub const XRES_MAGIC_PREVIEW_LEN: usize = 8;

/// 可选 `XRES` 静音包目标重定向条目名（原厂内置 160 B `-91 dB` 纯静音 MP3）。
pub const XRES_SILENT_TARGET_NAME: &str = "en_aux_mode.mp3";
/// 可选 `XRES` 静音包目标重定向 Flash 虚拟地址（`0x11000000 + 0x03240`）。
pub const XRES_SILENT_TARGET_FLASH_ADDR: u32 = 0x1100_3240;
/// 可选 `XRES` 静音包目标重定向大小（160 字节）。
pub const XRES_SILENT_TARGET_SIZE: u32 = 160;
/// 可选 `XRES` 静音包需原地重定向的 7 个活跃提示音条目名（目录项顺序与总数不变）。
pub const XRES_SILENT_PROMPT_TARGETS: [&str; 7] = [
    "en_connected.mp3",
    "en_disconnect.mp3",
    "en_max_vol.mp3",
    "en_mode_change.mp3",
    "en_pairing.mp3",
    "en_poweroff.mp3",
    "en_poweron.mp3",
];
/// `XRES.bin` 官方 `1.2.5` 精确目录项总数。
pub const XRES_EXPECTED_ENTRY_COUNT: usize = 163;
/// `XRES` 中受保护的 `HiFi4` DSP 固件条目（必须保证字节偏移与内容零位移）。
pub const XRES_HIFI4_PROTECTED_ENTRIES: [&str; 2] = ["hifi4_iram.bin", "hifi4_sram.bin"];
/// `XRES` 中受保护 `HiFi4` DSP 固件条目的精确 `(name, flash_addr, size)` 布局（与 `build_patch.py` 同源）。
pub const XRES_HIFI4_PROTECTED_LAYOUT: [(&str, u32, usize); 2] = [
    ("hifi4_iram.bin", XRES_BASE_ADDR + 0x0001_BF60, 1_568),
    ("hifi4_sram.bin", XRES_BASE_ADDR + 0x0001_C580, 108_320),
];

/// `firmware/baselines/manifest.json` 登记的 `1.2.5` 固件全零代码洞总数（`R0..R2/C1..C21/M1..M5`）。
pub const EXPECTED_CODE_CAVE_COUNT: usize = 29;

/// `nvramLayoutPeqExt`（Page 8 `0x840..0x88B`）常量唯一归口。
pub const V2_NVRAM_PEQ_EXT_PAGE: u8 = 8;
pub const V2_NVRAM_PEQ_EXT_START: u32 = 0x0840;
pub const V2_NVRAM_PEQ_EXT_END: u32 = 0x088B;
pub const V2_NVRAM_PEQ_EXT_SIZE: usize = 76;
pub const V2_NVRAM_PEQ_EXT_MAGIC: u32 = 0x4550;
pub const V2_NVRAM_PEQ_EXT_SCHEMA_VER: u8 = 1;
pub const V2_NVRAM_PEQ_EXT_RAM_MIRROR: u32 = 0x0001_7FB4;

/// `XRES.bin` 目录魔数（`"ENTR"` 每字节置位最高位）。
pub const XRES_MAGIC: [u8; 4] = [0xC5, 0xCE, 0xD4, 0xD2];
/// 官方误标 `MM3A-1.2.2.bin` 中出现的 Qualcomm `QCC514Xx` 魔数（勘误 E-10）。
pub const QUALCOMM_APPUHDR5_MAGIC: &[u8; 8] = b"APPUHDR5";

/// 解析、校验或重打包 `.fot` 容器时返回的错误枚举。
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FotError {
    #[error(
        "已拒绝误标的 Qualcomm APPUHDR5 镜像（{size} 字节；勘误 E-10：官方 1.2.2 .bin 不是 Bluetrum MM3A .fot）"
    )]
    MislabeledQualcommImage { size: usize },

    #[error("已拒绝命中基线台账黑名单的固件条目（版本 {version}）：{reason}")]
    RejectedByManifest { version: String, reason: String },

    #[error("内嵌基线台账 manifest.json 解析或一致性校验失败：{reason}")]
    ManifestError { reason: String },

    #[error(".fot 容器大小异常：{actual} 字节（必须精确等于 {expected} 字节）")]
    InvalidSize { actual: usize, expected: usize },

    #[error("无效的 FOT 魔数：{actual:02X?}（期望 `FOT\\0`）")]
    InvalidMagic { actual: [u8; 4] },

    #[error("无效的 ROM Product ID：0x{actual:08X}（期望 MM3A 0x{expected:08X}）")]
    InvalidProductId { actual: u32, expected: u32 },

    #[error("FOT 头（0x000..0x1FF）与镜像备份（0xD0200..0xD03FF）不一致")]
    HeaderMirrorMismatch,

    #[error("FOT 头 CRC 校验失败：存储值=0x{stored:04X}，计算值=0x{calculated:04X}")]
    HeaderCrcMismatch { stored: u16, calculated: u16 },

    #[error("INFO 四元 CRC 校验失败：存储值={stored:?}，计算值={calculated:?}")]
    InfoCrcMismatch {
        stored: [u16; 4],
        calculated: [u16; 4],
    },

    #[error("非预期的 Boot Header 构建标记：{actual:02X?}（期望 `QUEN`）")]
    InvalidBootTag { actual: [u8; 4] },

    #[error("Boot Header CRC 校验失败：存储值=0x{stored:04X}，计算值=0x{calculated:04X}")]
    BootHeaderCrcMismatch { stored: u16, calculated: u16 },

    #[error("非预期的引导布局：offset={offset}，size={size}（期望 1024, 3072）")]
    InvalidBootstrapLayout { offset: u32, size: u32 },

    #[error("Boot Loader CRC 校验失败：存储值=0x{stored:04X}，计算值=0x{calculated:04X}")]
    BootLoaderCrcMismatch { stored: u16, calculated: u16 },

    #[error("region_table CRC 校验失败：存储值=0x{stored:04X}，计算值=0x{calculated:04X}")]
    RegionTableCrcMismatch { stored: u16, calculated: u16 },

    #[error("非预期的 region_table 表项 {index}（{name}）")]
    InvalidRegionTableEntry { index: usize, name: &'static str },

    #[error("{name} 段头无效（偏移 0x{offset:X}）")]
    InvalidSectionHeader { name: &'static str, offset: usize },

    #[error("{name} 扇区 {sector} CRC 校验失败：存储值=0x{stored:04X}，计算值=0x{calculated:04X}")]
    SectorCrcMismatch {
        name: &'static str,
        sector: usize,
        stored: u16,
        calculated: u16,
    },

    #[error("{name} 聚合 CRC 校验失败：存储值=0x{stored:04X}，计算值=0x{calculated:04X}")]
    AggregateCrcMismatch {
        name: &'static str,
        stored: u16,
        calculated: u16,
    },

    #[error("替换的 {name} 大小无效：{actual} 字节（期望 {expected} 字节）")]
    InvalidReplacementSize {
        name: &'static str,
        actual: usize,
        expected: usize,
    },

    #[error("无效的 XRES 目录：{reason}")]
    InvalidXres { reason: String },

    #[error("重打包自检失败：{reason}")]
    RepackVerificationFailed { reason: &'static str },

    #[error("离线补丁构建被安全门禁拒绝：{reason}")]
    PatchRejected { reason: String },
}

/// 描述 `.fot` 容器内单个分区（`XCOD` 或 `XRES`）的元数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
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

/// 由 `inspect_fot` 与 `mm3a-cli fot inspect --json` 输出的可序列化检查报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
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

/// 全部段校验通过后的已解密 `.fot` 容器镜像。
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

/// 已解密 `XRES.bin` 资源归档中的单个目录项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct XresEntry {
    pub index: usize,
    pub name: String,
    pub flash_addr: u32,
    pub offset: usize,
    pub size: usize,
    pub magic_hex: String,
}
