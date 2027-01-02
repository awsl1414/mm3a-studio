//! 编译期嵌入并消费 `firmware/baselines/manifest.json` 唯一真相源。
//!
//! 杜绝在 Rust 代码中硬编码官方版本 SHA-256、ROM Product ID、代码洞布局或禁用命令副本。

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::layout::{
    CODE_SIZE, EXPECTED_CODE_CAVE_COUNT, FOT_SIZE, FotError, ROM_PRODUCT_ID, V2_NVRAM_PEQ_EXT_END,
    V2_NVRAM_PEQ_EXT_MAGIC, V2_NVRAM_PEQ_EXT_PAGE, V2_NVRAM_PEQ_EXT_RAM_MIRROR,
    V2_NVRAM_PEQ_EXT_SCHEMA_VER, V2_NVRAM_PEQ_EXT_SIZE, V2_NVRAM_PEQ_EXT_START,
};

const MANIFEST_JSON: &str = include_str!("../../../firmware/baselines/manifest.json");

static PARSED_MANIFEST: OnceLock<Result<BaselineManifest, FotError>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaselineProduct {
    pub name: String,
    pub model: String,
    pub uuid: String,
    pub rom_product_id: String,
    pub expected_fot_size_bytes: usize,
    pub fot_magic_hex: String,
    pub boot_tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareVersionEntry {
    pub version: String,
    pub catalog_name: String,
    pub uuid: String,
    pub local_file: String,
    pub size_bytes: usize,
    pub sha256: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectedFirmwareEntry {
    pub version: String,
    pub catalog_name: String,
    pub uuid: String,
    pub size_bytes: usize,
    pub sha256: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeCaveSpec {
    pub id: String,
    pub label: String,
    pub owner: String,
    pub module: String,
    pub xcod_start_hex: String,
    pub xcod_end_hex: String,
    pub runtime_va_start_hex: String,
    pub runtime_va_end_hex: String,
    pub size_bytes: usize,
    pub region: String,
    pub purpose: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForbiddenCommandSpec {
    pub transport: String,
    pub command_hex: String,
    pub name: String,
    pub errata_ref: String,
    pub permanently_forbidden: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NvramLayoutSpec {
    pub profile_ids: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NvramExtLayoutSpec {
    pub struct_name: String,
    pub nvram_page: u8,
    pub offset_start_hex: String,
    pub offset_end_hex: String,
    pub size_bytes: usize,
    pub magic_hex: String,
    pub schema_ver: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NvramPeqExtLayoutSpec {
    pub struct_name: String,
    pub nvram_page: u8,
    pub offset_start_hex: String,
    pub offset_end_hex: String,
    pub size_bytes: usize,
    pub ram_mirror_start_hex: String,
    pub magic_hex: String,
    pub schema_ver: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V2FirmwareReleaseSpec {
    pub build_revision: u16,
    pub release_tag: String,
    pub released_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaselineManifest {
    pub schema_version: u32,
    pub current_patch_baseline: String,
    pub v2_firmware_release: V2FirmwareReleaseSpec,
    pub product: BaselineProduct,
    pub firmware_versions: Vec<FirmwareVersionEntry>,
    pub rejected_firmware_entries: Vec<RejectedFirmwareEntry>,
    pub code_caves: Vec<CodeCaveSpec>,
    pub nvram_layout: NvramLayoutSpec,
    pub nvram_layout_ext: NvramExtLayoutSpec,
    pub nvram_layout_peq_ext: NvramPeqExtLayoutSpec,
    pub forbidden_commands: Vec<ForbiddenCommandSpec>,
}

impl CodeCaveSpec {
    /// 解析并返回该代码洞在 `XCOD` 中的闭区间范围 `(start, end)`（含端点）。
    pub fn xcod_range(&self) -> Result<(usize, usize), FotError> {
        let start = parse_hex_u32(&self.xcod_start_hex)? as usize;
        let end = parse_hex_u32(&self.xcod_end_hex)? as usize;
        if end < start || end >= CODE_SIZE {
            return Err(FotError::ManifestError {
                reason: format!(
                    "洞位 {} 的 XCOD 区间 0x{start:06X}..0x{end:06X} 非法或越界",
                    self.id
                ),
            });
        }
        let expected_size = end - start + 1;
        if expected_size != self.size_bytes {
            return Err(FotError::ManifestError {
                reason: format!(
                    "洞位 {} 的 sizeBytes ({}) 与区间跨度 ({expected_size}) 不一致",
                    self.id, self.size_bytes
                ),
            });
        }
        Ok((start, end))
    }
}

impl BaselineManifest {
    /// 按洞位 ID 查询 `manifest.json` 登记的代码洞定义。
    pub fn cave_by_id(&self, id: &str) -> Option<&CodeCaveSpec> {
        self.code_caves.iter().find(|c| c.id == id)
    }

    /// 按 `v2_profile_id`（`1`/`2`/`3`）查询 `nvramLayout.profileIds` 对应的规范 Profile 名。
    pub fn profile_name(&self, v2_profile_id: u8) -> Option<&str> {
        self.nvram_layout
            .profile_ids
            .get(&v2_profile_id.to_string())
            .map(String::as_str)
    }
}

fn parse_hex_u32(s: &str) -> Result<u32, FotError> {
    let trimmed = s
        .trim()
        .strip_prefix("0x")
        .or_else(|| s.trim().strip_prefix("0X"))
        .unwrap_or(s.trim());
    u32::from_str_radix(trimmed, 16).map_err(|err| FotError::ManifestError {
        reason: format!("无效的十六进制整数 `{s}`：{err}"),
    })
}

fn load_and_verify_manifest() -> Result<BaselineManifest, FotError> {
    let manifest: BaselineManifest =
        serde_json::from_str(MANIFEST_JSON).map_err(|err| FotError::ManifestError {
            reason: format!("JSON 解析失败：{err}"),
        })?;

    if manifest.product.expected_fot_size_bytes != FOT_SIZE {
        return Err(FotError::ManifestError {
            reason: format!(
                "expectedFotSizeBytes ({}) 与协议常量 FOT_SIZE ({FOT_SIZE}) 不一致",
                manifest.product.expected_fot_size_bytes
            ),
        });
    }

    let manifest_pid = parse_hex_u32(&manifest.product.rom_product_id)?;
    if manifest_pid != ROM_PRODUCT_ID {
        return Err(FotError::ManifestError {
            reason: format!(
                "romProductId (0x{manifest_pid:08X}) 与协议常量 ROM_PRODUCT_ID (0x{ROM_PRODUCT_ID:08X}) 不一致"
            ),
        });
    }

    if manifest.v2_firmware_release.build_revision == 0
        || manifest.v2_firmware_release.release_tag.trim().is_empty()
        || manifest.v2_firmware_release.released_at.trim().is_empty()
    {
        return Err(FotError::ManifestError {
            reason: format!(
                "v2FirmwareRelease 字段非法：buildRevision={} releaseTag={:?} releasedAt={:?}",
                manifest.v2_firmware_release.build_revision,
                manifest.v2_firmware_release.release_tag,
                manifest.v2_firmware_release.released_at,
            ),
        });
    }

    if manifest.code_caves.len() != EXPECTED_CODE_CAVE_COUNT {
        return Err(FotError::ManifestError {
            reason: format!(
                "codeCaves 数量异常：期望 {EXPECTED_CODE_CAVE_COUNT} 个洞位，实际为 {}",
                manifest.code_caves.len()
            ),
        });
    }

    if manifest.nvram_layout_ext.size_bytes != 16
        || parse_hex_u32(&manifest.nvram_layout_ext.magic_hex)? != 0x4532
    {
        return Err(FotError::ManifestError {
            reason: format!(
                "nvramLayoutExt 校验失败：size={} magic={}",
                manifest.nvram_layout_ext.size_bytes, manifest.nvram_layout_ext.magic_hex
            ),
        });
    }

    let peq_ext = &manifest.nvram_layout_peq_ext;
    let peq_start = parse_hex_u32(&peq_ext.offset_start_hex)?;
    let peq_end = parse_hex_u32(&peq_ext.offset_end_hex)?;
    let peq_ram = parse_hex_u32(&peq_ext.ram_mirror_start_hex)?;
    let peq_magic = parse_hex_u32(&peq_ext.magic_hex)?;
    if peq_ext.nvram_page != V2_NVRAM_PEQ_EXT_PAGE
        || peq_start != V2_NVRAM_PEQ_EXT_START
        || peq_end != V2_NVRAM_PEQ_EXT_END
        || peq_ext.size_bytes != V2_NVRAM_PEQ_EXT_SIZE
        || (peq_end - peq_start + 1) as usize != V2_NVRAM_PEQ_EXT_SIZE
        || peq_ram != V2_NVRAM_PEQ_EXT_RAM_MIRROR
        || peq_magic != V2_NVRAM_PEQ_EXT_MAGIC
        || peq_ext.schema_ver != V2_NVRAM_PEQ_EXT_SCHEMA_VER
    {
        return Err(FotError::ManifestError {
            reason: format!(
                "nvramLayoutPeqExt 校验失败：page={} range=0x{peq_start:X}..0x{peq_end:X} size={} ram=0x{peq_ram:08X} magic=0x{peq_magic:04X} ver={}",
                peq_ext.nvram_page, peq_ext.size_bytes, peq_ext.schema_ver
            ),
        });
    }

    Ok(manifest)
}

/// 返回已通过一致性自检的编译期嵌入 `firmware/baselines/manifest.json`。
pub fn baseline_manifest() -> Result<&'static BaselineManifest, FotError> {
    PARSED_MANIFEST
        .get_or_init(load_and_verify_manifest)
        .as_ref()
        .map_err(Clone::clone)
}

/// 根据 `firmware/baselines/manifest.json` 匹配已知官方原厂固件版本号。
pub fn known_official_version(sha256: &str) -> Option<&'static str> {
    let manifest = baseline_manifest().ok()?;
    manifest
        .firmware_versions
        .iter()
        .find(|entry| entry.sha256.eq_ignore_ascii_case(sha256))
        .map(|entry| entry.version.as_str())
}

/// 若给定 SHA-256 命中 `manifest.json` 中的 `rejectedFirmwareEntries`，返回对应黑名单项。
pub fn match_rejected_firmware(sha256: &str) -> Option<&'static RejectedFirmwareEntry> {
    let manifest = baseline_manifest().ok()?;
    manifest
        .rejected_firmware_entries
        .iter()
        .find(|entry| entry.sha256.eq_ignore_ascii_case(sha256))
}

/// 返回随 `mm3a-fot` 内嵌的统一自定义固件 `v2` 单调构建修订号（`manifest.json` SSOT）。
pub fn bundled_v2_build_revision() -> u16 {
    baseline_manifest().map_or(0, |m| m.v2_firmware_release.build_revision)
}

/// 返回随 `mm3a-fot` 内嵌的统一自定义固件 `v2` 发布标签（如 `"v2-r2"`）。
pub fn bundled_v2_release_tag() -> &'static str {
    baseline_manifest().map_or("", |m| m.v2_firmware_release.release_tag.as_str())
}

/// 返回随 `mm3a-fot` 内嵌的统一自定义固件 `v2` 发布日期（如 `"2027-01-02"`）。
pub fn bundled_v2_released_at() -> &'static str {
    baseline_manifest().map_or("", |m| m.v2_firmware_release.released_at.as_str())
}
