//! 纯 Rust 离线 `.fot` 补丁应用引擎（零操作系统 I/O，与 `firmware/tools/build_patch.py` 6 重静态安全门禁 100% 同构）。
//!
//! 供桌面端与 Android/iOS 移动端在无 Python 运行时环境下，基于用户提供的官方 `MM3A-1.2.5.fot`
//! 安全构建 `v2-lite`/`v2-full`/`v2-debug` 与可选 `XRES` 静音包固件镜像。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::crypto::sha256_hex;
use crate::layout::{
    CODE_SIZE, FOT_BLOCK_SIZE, FOT_SIZE, FotError, XRES_DIR_HEADER_SIZE, XRES_ENTRY_ADDR_OFFSET,
    XRES_ENTRY_SIZE, XRES_ENTRY_SIZE_OFFSET, XRES_EXPECTED_ENTRY_COUNT,
    XRES_HIFI4_PROTECTED_LAYOUT, XRES_SILENT_PROMPT_TARGETS, XRES_SILENT_TARGET_FLASH_ADDR,
    XRES_SILENT_TARGET_NAME, XRES_SILENT_TARGET_SIZE, XRES_SIZE,
};
use crate::manifest::{BaselineManifest, baseline_manifest};
use crate::repack::repack_fot;
use crate::unpack::unpack_fot;
use crate::xres::parse_xres;

/// 永久禁止的有线刷机关键词（与 `build_patch.py` `FORBIDDEN_NAME_TOKENS` 对齐，勘误 E-15）。
const FORBIDDEN_PATCH_TOKENS: [&str; 7] = [
    "usb_hid_ota",
    "usb_msc_scsi_ota",
    "msc_0xf0",
    "hid_0x3a",
    "wired_ota",
    "0x3a",
    "0xf0",
];

/// `v2-debug` 专属代码洞（`v2-lite` 与 `v2-full` 严禁触碰）。
const DEBUG_ONLY_CAVES: [&str; 3] = ["C7", "C10", "C15"];
/// `v2-full` 及以上专属代码洞（`v2-lite` 严禁触碰）。
const FULL_ONLY_CAVES: [&str; 12] = [
    "R0", "R2", "C4", "C6", "C8", "C9", "C11", "C12", "C13", "C14", "C16", "C17",
];

/// `lock_code_fota` iCache 锁定区间（`0x01B200..0x01BC00`），仅允许 `C3` 洞位与 3 处显式 Module D 锚点。
const LOCK_CODE_FOTA_RANGE: (usize, usize) = (0x0001_B200, 0x0001_BC00);
const LOCK_CODE_FOTA_ALLOWED_ANCHORS: [(usize, usize); 3] = [
    (0x0001_B6B6, 0x0001_B6BC), // ota_wdt_delay_250ms
    (0x0001_B6CA, 0x0001_B6D8), // ota_wdt_hard_reset
    (0x0001_B702, 0x0001_B706), // ota_disc_guard
];

/// 双片 ACM8625S 初始化表受保护前 3,689 B（分频 biquad 与 DRC/AGL 严禁触碰，仅末字节 `P00:04` 允许修正）。
const ACM_PROTECTED_TABLE_INTERIORS: [(usize, usize); 4] = [
    (0x0008_ECCC, 0x0008_FB35),
    (0x0008_FB38, 0x0009_09A1),
    (0x0009_09A4, 0x0009_180D),
    (0x0009_1810, 0x0009_2679),
];

/// 单条声明式 `XCOD` 字节级补丁块（带原字节 `expect_bytes` 防盲打核验）。
///
/// JSON 契约仅以小写十六进制字符串 `expectBytesHex` / `patchBytesHex` 作为唯一真相源，
/// Rust 结构体保留 `Vec<u8>` 字段以维持调用侧人体工学，并在 serde 边界严格 fail-closed 校验。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PatchChunk {
    pub id: String,
    #[serde(alias = "xcodOffset")]
    pub xcod_offset: u32,
    #[serde(rename = "expectBytesHex", with = "crate::crypto::serde_hex")]
    #[cfg_attr(feature = "schemars", schemars(with = "String"))]
    pub expect_bytes: Vec<u8>,
    #[serde(rename = "patchBytesHex", with = "crate::crypto::serde_hex")]
    #[cfg_attr(feature = "schemars", schemars(with = "String"))]
    pub patch_bytes: Vec<u8>,
}

/// 离线补丁包构建规格。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PatchBundleSpec {
    #[serde(alias = "profileId")]
    pub profile_id: String,
    #[serde(alias = "v2ProfileId")]
    pub v2_profile_id: u8,
    #[serde(default, alias = "buildRevision")]
    pub build_revision: u16,
    #[serde(default, alias = "releaseTag")]
    pub release_tag: String,
    #[serde(default, alias = "releasedAt")]
    pub released_at: String,
    #[serde(alias = "baselineSha256")]
    pub baseline_sha256: String,
    #[serde(alias = "requiredCaves")]
    pub required_caves: Vec<String>,
    pub patches: Vec<PatchChunk>,
    #[serde(default, alias = "enableXresSilentPack")]
    pub enable_xres_silent_pack: bool,
}

/// 通过全部 6 重安全门禁并完成回读复验后的补丁 `.fot` 构建产物。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PatchedFotArtifact {
    pub fot_bytes: Vec<u8>,
    pub output_sha256: String,
    pub baseline_sha256: String,
    pub profile_id: String,
    pub modified_xcod_bytes: usize,
    pub xres_silent_pack_applied: bool,
}

/// 将已解密的 `XRES.bin` 中 7 个活跃提示音目录项原地重定向至 `en_aux_mode.mp3`（`0x11003240`, `160 B`）。
///
/// 严格维持目录项总数、顺序以及 `hifi4_iram.bin`/`hifi4_sram.bin` 字节偏移与载荷零位移。
pub fn apply_xres_silent_pack(xres: &[u8]) -> Result<Vec<u8>, FotError> {
    if xres.len() != XRES_SIZE {
        return Err(FotError::InvalidReplacementSize {
            name: "XRES",
            actual: xres.len(),
            expected: XRES_SIZE,
        });
    }

    let entries_before = parse_xres(xres)?;
    if entries_before.len() != XRES_EXPECTED_ENTRY_COUNT {
        return Err(FotError::InvalidXres {
            reason: format!(
                "XRES 目录条目数异常：实际 {}，期望 {XRES_EXPECTED_ENTRY_COUNT}",
                entries_before.len()
            ),
        });
    }

    let silent_entry = entries_before
        .iter()
        .find(|e| e.name == XRES_SILENT_TARGET_NAME)
        .ok_or_else(|| FotError::InvalidXres {
            reason: format!("缺少静音重定向目标条目 `{XRES_SILENT_TARGET_NAME}`"),
        })?;
    if silent_entry.flash_addr != XRES_SILENT_TARGET_FLASH_ADDR
        || silent_entry.size != XRES_SILENT_TARGET_SIZE as usize
    {
        return Err(FotError::InvalidXres {
            reason: format!(
                "`{XRES_SILENT_TARGET_NAME}` 布局异常：实际 (0x{:08X}, {} B)，期望 (0x{XRES_SILENT_TARGET_FLASH_ADDR:08X}, {XRES_SILENT_TARGET_SIZE} B)",
                silent_entry.flash_addr, silent_entry.size
            ),
        });
    }

    let mut protected_before: Vec<(&str, usize, u32, usize)> =
        Vec::with_capacity(XRES_HIFI4_PROTECTED_LAYOUT.len());
    for &(name, expected_addr, expected_size) in &XRES_HIFI4_PROTECTED_LAYOUT {
        let entry = entries_before
            .iter()
            .find(|e| e.name == name)
            .ok_or_else(|| FotError::InvalidXres {
                reason: format!("缺少受保护 DSP 固件条目 `{name}`"),
            })?;
        if entry.flash_addr != expected_addr || entry.size != expected_size {
            return Err(FotError::InvalidXres {
                reason: format!(
                    "受保护 DSP 条目 `{name}` 布局异常：实际 (0x{:08X}, {} B)，期望 (0x{expected_addr:08X}, {expected_size} B)",
                    entry.flash_addr, entry.size
                ),
            });
        }
        protected_before.push((name, entry.index, entry.flash_addr, entry.size));
    }

    let mut out = xres.to_vec();
    for target_name in XRES_SILENT_PROMPT_TARGETS {
        let entry = entries_before
            .iter()
            .find(|e| e.name == target_name)
            .ok_or_else(|| FotError::InvalidXres {
                reason: format!("缺少待静音提示音条目 `{target_name}`"),
            })?;
        let rec_start = XRES_DIR_HEADER_SIZE + entry.index * XRES_ENTRY_SIZE;
        let addr_off = rec_start + XRES_ENTRY_ADDR_OFFSET;
        out[addr_off..addr_off + 4].copy_from_slice(&XRES_SILENT_TARGET_FLASH_ADDR.to_le_bytes());
        let size_off = rec_start + XRES_ENTRY_SIZE_OFFSET;
        out[size_off..size_off + 4].copy_from_slice(&XRES_SILENT_TARGET_SIZE.to_le_bytes());
    }

    let entries_after = parse_xres(&out)?;
    verify_xres_silent_pack_postconditions(
        xres,
        &out,
        &entries_before,
        &entries_after,
        &protected_before,
    )?;
    Ok(out)
}

fn verify_xres_silent_pack_postconditions(
    xres_before: &[u8],
    xres_after: &[u8],
    entries_before: &[crate::layout::XresEntry],
    entries_after: &[crate::layout::XresEntry],
    protected_before: &[(&str, usize, u32, usize)],
) -> Result<(), FotError> {
    if entries_after.len() != entries_before.len() {
        return Err(FotError::PatchRejected {
            reason: format!(
                "XRES 静音包处理后条目数发生变化：{} -> {}",
                entries_before.len(),
                entries_after.len()
            ),
        });
    }
    for (before, after) in entries_before.iter().zip(entries_after) {
        if before.index != after.index || before.name != after.name {
            return Err(FotError::PatchRejected {
                reason: format!(
                    "XRES 静音包目录顺序发生改变：#{} `{}` -> #{} `{}`",
                    before.index, before.name, after.index, after.name
                ),
            });
        }
    }
    for target_name in XRES_SILENT_PROMPT_TARGETS {
        let Some(after) = entries_after.iter().find(|e| e.name == target_name) else {
            return Err(FotError::PatchRejected {
                reason: format!("静音包回读缺少条目 `{target_name}`"),
            });
        };
        if after.flash_addr != XRES_SILENT_TARGET_FLASH_ADDR
            || after.size != XRES_SILENT_TARGET_SIZE as usize
        {
            return Err(FotError::PatchRejected {
                reason: format!("条目 `{target_name}` 重定向校验失败"),
            });
        }
    }
    for &(name, idx, flash_addr, size) in protected_before {
        let Some(after) = entries_after.get(idx) else {
            return Err(FotError::PatchRejected {
                reason: format!("受保护条目 `{name}` 索引失效"),
            });
        };
        if after.name != name || after.flash_addr != flash_addr || after.size != size {
            return Err(FotError::PatchRejected {
                reason: format!("安全阻断：受保护 DSP 条目 `{name}` 发生偏移或大小变化"),
            });
        }
        let off = after.offset;
        if xres_after[off..off + size] != xres_before[off..off + size] {
            return Err(FotError::PatchRejected {
                reason: format!("安全阻断：受保护 DSP 条目 `{name}` 净载荷遭到篡改"),
            });
        }
    }
    Ok(())
}

/// 对官方基线 `.fot` 执行与 `build_patch.py` 同构的 6 重静态安全门禁并生成补丁 `.fot`。
#[allow(clippy::too_many_lines)]
pub fn apply_patch_bundle(
    stock_fot: &[u8],
    spec: &PatchBundleSpec,
) -> Result<PatchedFotArtifact, FotError> {
    let manifest = baseline_manifest()?;

    // 门禁 1：基线容器 E-10 完整性、XRES 合法性与 SHA-256 精确匹配。
    let baseline = unpack_fot(stock_fot)?;
    let _ = parse_xres(&baseline.xres)?;

    let expected_sha = spec.baseline_sha256.trim();
    if expected_sha.is_empty() || !baseline.fot_sha256.eq_ignore_ascii_case(expected_sha) {
        return Err(FotError::PatchRejected {
            reason: format!(
                "基线 SHA-256 不匹配：规格要求 `{expected_sha}`，实际 `{}`",
                baseline.fot_sha256
            ),
        });
    }

    let profile_id = spec.profile_id.trim();
    if profile_id.is_empty() {
        return Err(FotError::PatchRejected {
            reason: "profile_id 不能为空".to_owned(),
        });
    }
    let expected_profile =
        manifest
            .profile_name(spec.v2_profile_id)
            .ok_or_else(|| FotError::PatchRejected {
                reason: format!(
                    "未知的 v2_profile_id={}（未在 manifest.json nvramLayout.profileIds 中登记）",
                    spec.v2_profile_id
                ),
            })?;
    if expected_profile != profile_id {
        return Err(FotError::PatchRejected {
            reason: format!(
                "profile_id=`{profile_id}` 与 v2_profile_id={} 对应的 `{expected_profile}` 不一致",
                spec.v2_profile_id
            ),
        });
    }

    // 门禁 2：拦截永久禁止的 HID 0x3A / MSC 0xF0 有线刷机（勘误 E-15）。
    verify_forbidden_command_guards(profile_id, &spec.patches)?;

    // 门禁 3：从内嵌 manifest.json 校验全部声明洞位存在、档位隔离、互不重叠且在基线 XCOD 中 100% 全零。
    let mut cave_ranges: Vec<(&str, usize, usize)> = Vec::with_capacity(spec.required_caves.len());
    let mut seen_caves: BTreeSet<&str> = BTreeSet::new();
    for cid in &spec.required_caves {
        if !seen_caves.insert(cid.as_str()) {
            return Err(FotError::PatchRejected {
                reason: format!("required_caves 包含重复洞位 ID：`{cid}`"),
            });
        }
        verify_cave_allowed_for_profile(profile_id, cid)?;
        let cave = manifest
            .cave_by_id(cid)
            .ok_or_else(|| FotError::PatchRejected {
                reason: format!("未知代码洞 ID：`{cid}`"),
            })?;
        let (start, end) = cave.xcod_range()?;
        let nonzero = baseline.xcod[start..=end]
            .iter()
            .filter(|&&b| b != 0)
            .count();
        if nonzero != 0 {
            return Err(FotError::PatchRejected {
                reason: format!(
                    "洞位冲突：{cid} (0x{start:06X}..0x{end:06X}) 在基线 XCOD 中存在 {nonzero} 字节非零数据"
                ),
            });
        }
        cave_ranges.push((cave.id.as_str(), start, end));
    }
    cave_ranges.sort_by_key(|(_, start, _)| *start);
    for pair in cave_ranges.windows(2) {
        let (prev_id, _, prev_end) = pair[0];
        let (curr_id, curr_start, _) = pair[1];
        if curr_start <= prev_end {
            return Err(FotError::PatchRejected {
                reason: format!("声明的洞位区间重叠：{prev_id} 与 {curr_id}"),
            });
        }
    }

    // 门禁 4：校验补丁合法性、洞位与受保护区隔离、无重叠、逐字节核验 expect_bytes 后应用至 XCOD 副本。
    validate_patch_chunks(&spec.patches)?;
    verify_patch_regions_and_caves(profile_id, manifest, &seen_caves, &spec.patches)?;

    let mut patched_xcod = baseline.xcod.clone();
    let mut modified_xcod_bytes = 0_usize;
    for chunk in &spec.patches {
        let start = chunk.xcod_offset as usize;
        let end = start + chunk.patch_bytes.len();
        let actual = &patched_xcod[start..end];
        if actual != chunk.expect_bytes.as_slice() {
            return Err(FotError::PatchRejected {
                reason: format!(
                    "补丁 `{}` @ 0x{:06X} expect_bytes 不匹配（拒绝盲打）",
                    chunk.id, chunk.xcod_offset
                ),
            });
        }
        modified_xcod_bytes += chunk
            .expect_bytes
            .iter()
            .zip(&chunk.patch_bytes)
            .filter(|(a, b)| a != b)
            .count();
        patched_xcod[start..end].copy_from_slice(&chunk.patch_bytes);
    }

    // 门禁 5：可选应用 XRES 静音包（否则保持 XRES 100% 字节不动）并调用 repack_fot。
    let patched_xres = if spec.enable_xres_silent_pack {
        Some(apply_xres_silent_pack(&baseline.xres)?)
    } else {
        None
    };
    let fot_bytes = repack_fot(stock_fot, &patched_xcod, patched_xres.as_deref())?;

    // 门禁 6：完整回读复验大小对齐、不可变区零改动、XCOD 与 XRES 一致性。
    if fot_bytes.len() != FOT_SIZE || !fot_bytes.len().is_multiple_of(FOT_BLOCK_SIZE) {
        return Err(FotError::RepackVerificationFailed {
            reason: "补丁重打包产物长度与 512 B 块对齐校验失败",
        });
    }
    let rebuilt = unpack_fot(&fot_bytes)?;
    let _ = parse_xres(&rebuilt.xres)?;

    if rebuilt.boot_loader != baseline.boot_loader
        || rebuilt.boot_header != baseline.boot_header
        || rebuilt.info_block != baseline.info_block
    {
        return Err(FotError::PatchRejected {
            reason: "安全阻断：不可变分区（boot_loader / boot_header / info_block）遭到修改"
                .to_owned(),
        });
    }
    if !spec.enable_xres_silent_pack && rebuilt.xres != baseline.xres {
        return Err(FotError::PatchRejected {
            reason: "安全阻断：未启用 XRES 静音包但 XRES 遭到修改".to_owned(),
        });
    }
    if rebuilt.xcod != patched_xcod {
        return Err(FotError::RepackVerificationFailed {
            reason: "回读解出的 XCOD 与补丁字节不一致",
        });
    }

    let output_sha256 = sha256_hex(&fot_bytes);
    Ok(PatchedFotArtifact {
        fot_bytes,
        output_sha256,
        baseline_sha256: baseline.fot_sha256,
        profile_id: profile_id.to_owned(),
        modified_xcod_bytes,
        xres_silent_pack_applied: spec.enable_xres_silent_pack,
    })
}

fn verify_cave_allowed_for_profile(profile_id: &str, cave_id: &str) -> Result<(), FotError> {
    if profile_id != "v2-debug" && DEBUG_ONLY_CAVES.contains(&cave_id) {
        return Err(FotError::PatchRejected {
            reason: format!("档位隔离拦截：`{profile_id}` 严禁使用调试专属洞位 `{cave_id}`"),
        });
    }
    if profile_id == "v2-lite" && FULL_ONLY_CAVES.contains(&cave_id) {
        return Err(FotError::PatchRejected {
            reason: format!("档位隔离拦截：`v2-lite` 严禁使用高档专属洞位 `{cave_id}`"),
        });
    }
    Ok(())
}

fn verify_patch_regions_and_caves(
    profile_id: &str,
    manifest: &BaselineManifest,
    declared_caves: &BTreeSet<&str>,
    patches: &[PatchChunk],
) -> Result<(), FotError> {
    let mut all_caves: Vec<(&str, usize, usize)> = Vec::with_capacity(manifest.code_caves.len());
    for cave in &manifest.code_caves {
        let (c_start, c_end_incl) = cave.xcod_range()?;
        all_caves.push((cave.id.as_str(), c_start, c_end_incl));
    }

    for chunk in patches {
        let start = chunk.xcod_offset as usize;
        let end = start + chunk.patch_bytes.len();
        let mut inside_declared_c3 = false;

        // 1. 任意命中代码洞的补丁块必须落入已声明且符合档位隔离的单个洞位边界内（禁止跨洞溢出或越权写入未声明洞位）。
        for &(cid, c_start, c_end_incl) in &all_caves {
            let c_end_excl = c_end_incl + 1;
            if start < c_end_excl && end > c_start {
                if !declared_caves.contains(cid) {
                    return Err(FotError::PatchRejected {
                        reason: format!(
                            "安全阻断：补丁 `{}` (0x{start:06X}..0x{end:06X}) 命中未在 required_caves 声明的代码洞 `{cid}`",
                            chunk.id
                        ),
                    });
                }
                verify_cave_allowed_for_profile(profile_id, cid)?;
                if start < c_start || end > c_end_excl {
                    return Err(FotError::PatchRejected {
                        reason: format!(
                            "安全阻断：补丁 `{}` (0x{start:06X}..0x{end:06X}) 越出代码洞 `{cid}` 边界 (0x{c_start:06X}..0x{c_end_excl:06X})",
                            chunk.id
                        ),
                    });
                }
                if cid == "C3" {
                    inside_declared_c3 = true;
                }
            }
        }

        // 2. 保护 lock_code_fota (0x01B200..0x01BC00)：仅允许 C3 洞位与 3 处显式 Module D 锚点。
        let (fota_start, fota_end) = LOCK_CODE_FOTA_RANGE;
        if start < fota_end && end > fota_start && !inside_declared_c3 {
            let allowed_anchor = LOCK_CODE_FOTA_ALLOWED_ANCHORS
                .iter()
                .any(|&(a_start, a_end)| start >= a_start && end <= a_end);
            if !allowed_anchor {
                return Err(FotError::PatchRejected {
                    reason: format!(
                        "安全阻断：补丁 `{}` (0x{start:06X}..0x{end:06X}) 越权触碰 lock_code_fota 受保护区间",
                        chunk.id
                    ),
                });
            }
        }

        // 3. 保护双片 ACM8625S 初始化表前 3,689 B（分频 biquad / DRC 禁改，仅末字节 P00:04 允许修正）。
        for &(tbl_start, tbl_end) in &ACM_PROTECTED_TABLE_INTERIORS {
            if start < tbl_end && end > tbl_start {
                return Err(FotError::PatchRejected {
                    reason: format!(
                        "安全阻断：补丁 `{}` (0x{start:06X}..0x{end:06X}) 触碰 ACM8625S 受保护分频/DRC 表 (0x{tbl_start:06X}..0x{tbl_end:06X})",
                        chunk.id
                    ),
                });
            }
        }
    }
    Ok(())
}

fn contains_forbidden_token(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    FORBIDDEN_PATCH_TOKENS
        .iter()
        .copied()
        .find(|tok| lower.contains(tok))
}

fn verify_forbidden_command_guards(
    profile_id: &str,
    patches: &[PatchChunk],
) -> Result<(), FotError> {
    let manifest = baseline_manifest()?;
    let has_3a = manifest
        .forbidden_commands
        .iter()
        .any(|c| c.permanently_forbidden && c.command_hex.eq_ignore_ascii_case("0x3A"));
    let has_f0 = manifest
        .forbidden_commands
        .iter()
        .any(|c| c.permanently_forbidden && c.command_hex.eq_ignore_ascii_case("0xF0"));
    if !has_3a || !has_f0 {
        return Err(FotError::ManifestError {
            reason: "manifest.json 缺少 0x3A 或 0xF0 永久禁用命令声明".to_owned(),
        });
    }

    if let Some(tok) = contains_forbidden_token(profile_id) {
        return Err(FotError::PatchRejected {
            reason: format!(
                "安全阻断：profile_id `{profile_id}` 命中禁用有线刷机标识 `{tok}`（E-15）"
            ),
        });
    }
    for chunk in patches {
        if let Some(tok) = contains_forbidden_token(&chunk.id) {
            return Err(FotError::PatchRejected {
                reason: format!(
                    "安全阻断：补丁 `{}` 命中禁用有线刷机命令/标识 `{tok}`（E-15）",
                    chunk.id
                ),
            });
        }
    }
    Ok(())
}

fn validate_patch_chunks(patches: &[PatchChunk]) -> Result<(), FotError> {
    let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
    let mut spans: Vec<(&str, usize, usize)> = Vec::with_capacity(patches.len());

    for chunk in patches {
        let id = chunk.id.trim();
        if id.is_empty() {
            return Err(FotError::PatchRejected {
                reason: "补丁块 id 不能为空".to_owned(),
            });
        }
        if !seen_ids.insert(id) {
            return Err(FotError::PatchRejected {
                reason: format!("存在重复补丁块 ID：`{id}`"),
            });
        }
        if chunk.expect_bytes.len() != chunk.patch_bytes.len() {
            return Err(FotError::PatchRejected {
                reason: format!(
                    "补丁 `{id}` expect_bytes ({} B) 与 patch_bytes ({} B) 长度不一致",
                    chunk.expect_bytes.len(),
                    chunk.patch_bytes.len()
                ),
            });
        }
        if chunk.patch_bytes.is_empty() {
            return Err(FotError::PatchRejected {
                reason: format!("补丁 `{id}` 字节内容不能为空"),
            });
        }
        let start = chunk.xcod_offset as usize;
        let end =
            start
                .checked_add(chunk.patch_bytes.len())
                .ok_or_else(|| FotError::PatchRejected {
                    reason: format!("补丁 `{id}` 偏移溢出"),
                })?;
        if end > CODE_SIZE {
            return Err(FotError::PatchRejected {
                reason: format!(
                    "补丁 `{id}` (0x{start:06X}..0x{end:06X}) 超出 XCOD 范围 (0x{CODE_SIZE:06X})"
                ),
            });
        }
        spans.push((id, start, end));
    }

    spans.sort_by_key(|(_, start, _)| *start);
    for pair in spans.windows(2) {
        let (prev_id, _, prev_end) = pair[0];
        let (curr_id, curr_start, _) = pair[1];
        if curr_start < prev_end {
            return Err(FotError::PatchRejected {
                reason: format!(
                    "补丁字节区间重叠：`{prev_id}` 结束于 0x{prev_end:06X}，与 `{curr_id}` (0x{curr_start:06X}) 冲突"
                ),
            });
        }
    }
    Ok(())
}

const BUILTIN_BUNDLE_V2_LITE_JSON: &str =
    include_str!("../../../firmware/patches/bundles/v2-lite.json");
const BUILTIN_BUNDLE_V2_FULL_JSON: &str =
    include_str!("../../../firmware/patches/bundles/v2-full.json");
const BUILTIN_BUNDLE_V2_DEBUG_JSON: &str =
    include_str!("../../../firmware/patches/bundles/v2-debug.json");

/// 按唯一真相源加载内嵌开源 RV32IMC 补丁包规格（零专有固件字节），并锁定官方 `1.2.5` 基线 SHA-256。
pub fn builtin_patch_bundle(
    profile_id: &str,
    enable_xres_silent_pack: bool,
) -> Result<PatchBundleSpec, FotError> {
    let raw_json = match profile_id {
        "v2-lite" => BUILTIN_BUNDLE_V2_LITE_JSON,
        "v2-full" => BUILTIN_BUNDLE_V2_FULL_JSON,
        "v2-debug" => BUILTIN_BUNDLE_V2_DEBUG_JSON,
        other => {
            return Err(FotError::PatchRejected {
                reason: format!(
                    "不支持的离线补丁档位 `{other}`（仅允许 v2-lite / v2-full / v2-debug）"
                ),
            });
        }
    };

    let mut spec: PatchBundleSpec =
        serde_json::from_str(raw_json).map_err(|err| FotError::PatchRejected {
            reason: format!("内嵌开源补丁包 `{profile_id}` JSON 解析失败：{err}"),
        })?;
    let manifest = baseline_manifest()?;
    let stock_125_sha = manifest
        .firmware_versions
        .iter()
        .find(|entry| entry.version == "1.2.5")
        .map(|entry| entry.sha256.as_str())
        .ok_or_else(|| FotError::PatchRejected {
            reason: "基线台账缺少官方 1.2.5 SHA-256 登记".to_owned(),
        })?;
    if !spec.baseline_sha256.eq_ignore_ascii_case(stock_125_sha) {
        return Err(FotError::PatchRejected {
            reason: format!(
                "内嵌补丁包 `{profile_id}` baseline_sha256 与 manifest.json 1.2.5 不一致"
            ),
        });
    }
    let rel = &manifest.v2_firmware_release;
    if spec.build_revision != rel.build_revision
        || spec.release_tag != rel.release_tag
        || spec.released_at != rel.released_at
    {
        return Err(FotError::PatchRejected {
            reason: format!(
                "内嵌补丁包 `{profile_id}` 发布元数据 ({}, {:?}, {:?}) 与 manifest.json ({}, {:?}, {:?}) 不一致",
                spec.build_revision,
                spec.release_tag,
                spec.released_at,
                rel.build_revision,
                rel.release_tag,
                rel.released_at,
            ),
        });
    }
    spec.enable_xres_silent_pack = enable_xres_silent_pack;
    Ok(spec)
}

/// 基于解密后的 `XCOD` 与 `XRES` 字节特征真实识别 `.fot` 档位与静音提示音包状态（严禁凭文件名猜测）。
///
/// 返回 `(detected_profile, xres_silent_pack)`，其中 `detected_profile` 为
/// `Some("stock-1.2.5" | "v2-lite" | "v2-full" | "v2-debug")` 或 `None`。
pub fn detect_fot_profile_from_bytes(
    fot_bytes: &[u8],
) -> Result<(Option<&'static str>, bool), FotError> {
    let image = unpack_fot(fot_bytes)?;
    let xres_entries = parse_xres(&image.xres)?;
    let xres_silent = XRES_SILENT_PROMPT_TARGETS.iter().all(|name| {
        xres_entries.iter().any(|entry| {
            entry.name == *name
                && entry.flash_addr == XRES_SILENT_TARGET_FLASH_ADDR
                && entry.size == XRES_SILENT_TARGET_SIZE as usize
        })
    });

    if crate::manifest::known_official_version(&image.fot_sha256) == Some("1.2.5") {
        return Ok((Some("stock-1.2.5"), xres_silent));
    }

    let manifest = baseline_manifest()?;
    for profile in ["v2-debug", "v2-full", "v2-lite"] {
        let bundle = builtin_patch_bundle(profile, false)?;
        let all_matched = bundle.patches.iter().all(|chunk| {
            let start = chunk.xcod_offset as usize;
            let Some(end) = start.checked_add(chunk.patch_bytes.len()) else {
                return false;
            };
            image
                .xcod
                .get(start..end)
                .is_some_and(|slice| slice == chunk.patch_bytes.as_slice())
        });
        if all_matched && uncovered_cave_bytes_are_zero(&image.xcod, manifest, &bundle)? {
            return Ok((Some(profile), xres_silent));
        }
    }

    Ok((None, xres_silent))
}

fn uncovered_cave_bytes_are_zero(
    xcod: &[u8],
    manifest: &BaselineManifest,
    bundle: &PatchBundleSpec,
) -> Result<bool, FotError> {
    for cave in &manifest.code_caves {
        let (c_start, c_end_incl) = cave.xcod_range()?;
        let c_end_excl = c_end_incl + 1;
        let mut covered: Vec<(usize, usize)> = bundle
            .patches
            .iter()
            .filter_map(|chunk| {
                let p_start = chunk.xcod_offset as usize;
                let p_end = p_start.checked_add(chunk.patch_bytes.len())?;
                let lo = p_start.max(c_start);
                let hi = p_end.min(c_end_excl);
                (lo < hi).then_some((lo, hi))
            })
            .collect();
        covered.sort_unstable_by_key(|&(lo, _)| lo);
        let mut cursor = c_start;
        for (lo, hi) in covered {
            if cursor < lo && xcod[cursor..lo].iter().any(|&b| b != 0) {
                return Ok(false);
            }
            cursor = cursor.max(hi);
        }
        if cursor < c_end_excl && xcod[cursor..c_end_excl].iter().any(|&b| b != 0) {
            return Ok(false);
        }
    }
    Ok(true)
}
