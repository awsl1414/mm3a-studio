//! 真实核心桥接模块：委托 `mm3a-protocol`（`AutoEQ` / APO）、`mm3a-fot`（`.fot` 校验与离线构建）、
//! `mm3a-community`（多区域账号与安全凭据存储）与 `mm3a-core::debug_guard`（ACM8625S I2C 护栏）。
//!
//! 生产路径严禁任何 `unsafe`、`unwrap()`、`expect()`、`panic!`，严禁静默吞错或明文输出凭据。

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mm3a_community::{
    AccountLoginRequest, CommunityClient, CommunityClientConfig, CommunityPeqBand,
    CommunityPeqConfig, CommunityRegion, CredentialStore, PeqListQuery, mask_account_hint,
    sanitize_community_peq_for_mm3a,
};
use mm3a_core::{
    ACM8625S_ADDR_MASTER_RIGHT, ACM8625S_ADDR_SLAVE_LEFT, is_allowed_acm_addr,
    validate_acm_i2c_read, validate_acm_i2c_write,
};
use mm3a_fot::{
    FOT_SIZE, FotInspection, PatchBundleSpec, PatchChunk, XRES_SILENT_PROMPT_TARGETS,
    XRES_SILENT_TARGET_FLASH_ADDR, XRES_SILENT_TARGET_SIZE, apply_patch_bundle, inspect_fot,
    parse_xres, unpack_fot,
};
use mm3a_protocol::constants::{
    MM3A_PRODUCT_UUID, PEQ_BAND_COUNT, PEQ_GAIN_MAX_DB, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, FilterType, FrPoint, PeqBand, ProtocolError, clamp_pre_gain_db,
    format_apo_text, hid, parse_apo_text, solve_autoeq,
};
use serde_json::{Value, json};

use crate::dto::{
    ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, BuildPatchFotRequest,
    CommunityLikeResultDto, CommunityLoginRequest, CommunityPresetRemoteDto, CommunityRegionDto,
    CommunitySessionDto, DetectedFotProfile, I2cRegisterSnapshotDto, PatchFotInspectDto,
    PatchProfileId, PublishPresetRequest,
};
use crate::error::CommandError;

const DEFAULT_PEQ_FREQS_HZ: [u16; PEQ_BAND_COUNT] =
    [62, 125, 250, 500, 1_000, 2_500, 6_000, 12_000];
const AUTOEQ_MIN_POINTS: usize = 2;
const AUTOEQ_MIN_MAX_BOOST_DB: f32 = 0.0;
const COMMUNITY_DEFAULT_PAGE_SIZE: u32 = 30;
const FORBIDDEN_WIRED_OTA_TOKENS: [&str; 7] = [
    "usb_hid_ota",
    "usb_msc_scsi_ota",
    "msc_0xf0",
    "hid_0x3a",
    "wired_ota",
    "0x3a",
    "0xf0",
];

/// 将少于 8 段的频段列表补齐为固定 8 段（`0..=7`），空余槽位标记为 `FilterType::Off`。
pub fn pad_peq_bands_to_eight(active: &[PeqBand]) -> Vec<PeqBand> {
    DEFAULT_PEQ_FREQS_HZ
        .iter()
        .enumerate()
        .map(|(idx, &default_freq)| {
            #[allow(clippy::cast_possible_truncation)]
            let slot = idx as u8;
            if let Some(band) = active.get(idx) {
                PeqBand {
                    index: slot,
                    ..*band
                }
            } else {
                PeqBand {
                    index: slot,
                    freq_hz: default_freq,
                    q: 1.0,
                    gain_db: 0.0,
                    filter_type: FilterType::Off,
                }
            }
        })
        .collect()
}

/// 解析 CSV / TSV / REW `.txt` 频响测量文本为 `(freq_hz, spl_db)` 采样点集合。
pub fn parse_measurement_text(text: &str) -> Vec<FrPoint> {
    let mut points = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('*') {
            continue;
        }
        let cleaned = trimmed.split('#').next().unwrap_or("").trim();
        let mut nums = cleaned
            .split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
            .filter(|tok| !tok.is_empty());
        let (Some(freq_tok), Some(spl_tok)) = (nums.next(), nums.next()) else {
            continue;
        };
        let (Ok(freq_hz), Ok(spl_db)) = (freq_tok.parse::<f64>(), spl_tok.parse::<f64>()) else {
            continue;
        };
        if freq_hz.is_finite() && freq_hz > 0.0 && spl_db.is_finite() {
            points.push(FrPoint { freq_hz, spl_db });
        }
    }
    points
}

/// 委托 `mm3a_protocol::autoeq::solve_autoeq` 求解安全 8 段房间校准 PEQ，强制 `recommendedPreGainDb <= 0.0`。
pub fn solve_autoeq_command(
    req: &AutoEqSolveRequest,
    default_sample_rate_hz: u32,
) -> Result<AutoEqSolveResult, CommandError> {
    if !req.max_boost_db.is_finite()
        || !(AUTOEQ_MIN_MAX_BOOST_DB..=PEQ_GAIN_MAX_DB).contains(&req.max_boost_db)
    {
        return Err(CommandError::invalid_args(
            format!(
                "maxBoostDb 必须在 [{AUTOEQ_MIN_MAX_BOOST_DB}, {PEQ_GAIN_MAX_DB}] dB 范围内，实际为 {}",
                req.max_boost_db
            ),
            Some(json!({
                "reason": "autoeq_invalid_max_boost",
                "maxBoostDb": req.max_boost_db,
            })),
        ));
    }

    let points = parse_measurement_text(&req.measurement_text);
    if points.len() < AUTOEQ_MIN_POINTS {
        return Err(CommandError::invalid_args(
            format!(
                "AutoEQ 至少需要 {AUTOEQ_MIN_POINTS} 个有效 (Hz, dB) 测量点，当前仅解析到 {} 个",
                points.len()
            ),
            Some(json!({
                "reason": "autoeq_insufficient_points",
                "pointCount": points.len(),
            })),
        ));
    }

    let sample_rate_hz = f64::from(req.sample_rate_hz.unwrap_or(default_sample_rate_hz).max(1));
    let options = AutoEqOptions {
        sample_rate_hz,
        max_boost_db: req.max_boost_db,
        band_count: PEQ_BAND_COUNT,
    };
    let solution = solve_autoeq(&points, req.target_curve.into_protocol(), &options).map_err(
        |err| match err {
            ProtocolError::InvalidParameter {
                field: "measured", ..
            } => CommandError::invalid_args(
                err.to_string(),
                Some(json!({
                    "reason": "autoeq_insufficient_points",
                    "pointCount": points.len(),
                })),
            ),
            other => CommandError::from(other),
        },
    )?;

    let mut safe_pre_gain = clamp_pre_gain_db(solution.recommended_pre_gain_db);
    if safe_pre_gain == 0.0 {
        safe_pre_gain = 0.0;
    }

    Ok(AutoEqSolveResult {
        bands: pad_peq_bands_to_eight(&solution.bands),
        recommended_pre_gain_db: safe_pre_gain,
        rms_error_before_db: solution.rms_error_before_db,
        rms_error_after_db: solution.rms_error_after_db,
        point_count: points.len(),
        target_curve: req.target_curve,
    })
}

/// 委托 `mm3a_protocol::apo::parse_apo_text` 导入 Equalizer APO / REW 文本并执行 E-07 防削波钳位。
pub fn import_apo_text_command(text: &str) -> Result<ApoImportResult, CommandError> {
    if text.trim().is_empty() {
        return Err(CommandError::invalid_args(
            "Equalizer APO / REW 文本不能为空",
            Some(json!({ "reason": "apo_empty_document" })),
        ));
    }

    let doc = parse_apo_text(text).map_err(|err| match err {
        ProtocolError::InvalidParameter {
            field: "apo.bands",
            reason,
        } => CommandError::invalid_args(
            reason,
            Some(json!({
                "reason": "peq_band_count_invalid",
                "expectedCount": PEQ_BAND_COUNT,
            })),
        ),
        other => CommandError::invalid_args(
            other.to_string(),
            Some(json!({ "reason": "apo_parse_error" })),
        ),
    })?;

    if doc.bands.is_empty() && doc.preamp_db.is_none() {
        return Err(CommandError::invalid_args(
            "未在文本中识别到合法的 Equalizer APO / REW Filter 或 Preamp 行",
            Some(json!({ "reason": "apo_empty_document" })),
        ));
    }

    let active_band_count = doc
        .bands
        .iter()
        .filter(|b| b.filter_type != FilterType::Off)
        .count();
    let (bands_array, safe_pre_gain) = doc.to_safe_mm3a_peq().map_err(|err| {
        CommandError::invalid_args(
            err.to_string(),
            Some(json!({ "reason": "apo_parse_error" })),
        )
    })?;
    let clamped_positive_preamp = doc.preamp_db.is_some_and(|v| v > PRE_GAIN_MAX_DB);
    let safe_pre_gain_db = clamp_pre_gain_db(safe_pre_gain);

    Ok(ApoImportResult {
        bands: bands_array.to_vec(),
        raw_preamp_db: doc.preamp_db,
        safe_pre_gain_db: if safe_pre_gain_db == 0.0 {
            0.0
        } else {
            safe_pre_gain_db
        },
        clamped_positive_preamp,
        active_band_count,
    })
}

/// 委托 `mm3a_protocol::apo::format_apo_text` 导出 Equalizer APO / REW 文本（严格校验 `preGainDb <= 0.0`）。
pub fn export_apo_text_command(
    bands: &[PeqBand],
    pre_gain_db: f32,
) -> Result<String, CommandError> {
    if !pre_gain_db.is_finite() || !(PRE_GAIN_MIN_DB..=PRE_GAIN_MAX_DB).contains(&pre_gain_db) {
        return Err(CommandError::invalid_args(
            format!(
                "PRE_GAIN 必须严格限制在 [{PRE_GAIN_MIN_DB}, {PRE_GAIN_MAX_DB}] dB 内（严禁正增益防削波，E-07），实际为 {pre_gain_db} dB"
            ),
            Some(json!({
                "reason": "pre_gain_out_of_range",
                "preGainDb": pre_gain_db,
                "minDb": PRE_GAIN_MIN_DB,
                "maxDb": PRE_GAIN_MAX_DB,
            })),
        ));
    }
    if bands.len() > PEQ_BAND_COUNT {
        return Err(CommandError::invalid_args(
            format!(
                "导出 APO 最多允许 {PEQ_BAND_COUNT} 个频段，实际传入 {} 个",
                bands.len()
            ),
            Some(json!({
                "reason": "peq_band_count_invalid",
                "actualCount": bands.len(),
                "expectedCount": PEQ_BAND_COUNT,
            })),
        ));
    }

    let mut sorted = bands.to_vec();
    sorted.sort_by_key(|b| b.index);
    for band in &sorted {
        hid::validate_peq_band(band).map_err(|err| {
            CommandError::invalid_args(
                err.to_string(),
                Some(json!({ "reason": "peq_bands_invalid" })),
            )
        })?;
    }

    let doc = ApoPeqDocument {
        preamp_db: Some(if pre_gain_db == 0.0 { 0.0 } else { pre_gain_db }),
        bands: sorted,
    };
    Ok(format_apo_text(&doc).trim_end().to_owned())
}

// ============================================================================
// 离线 `.fot` 全量 E-10 门禁校验与补丁构建（100% 委托 `mm3a-fot`）
// ============================================================================

fn canonical_module_a_chunks() -> Vec<PatchChunk> {
    vec![
        PatchChunk {
            id: "uac1_fu2_ac_len".to_owned(),
            xcod_offset: 0x0000_C58A,
            expect_bytes: vec![0x93, 0x07, 0x30, 0x03],
            patch_bytes: vec![0x93, 0x07, 0xD0, 0x03],
        },
        PatchChunk {
            id: "uac1_fu2_lui_src".to_owned(),
            xcod_offset: 0x0000_C59E,
            expect_bytes: vec![0xB7, 0xC5, 0x00, 0x10],
            patch_bytes: vec![0xB7, 0xF5, 0x00, 0x10],
        },
        PatchChunk {
            id: "uac1_fu2_chain_len".to_owned(),
            xcod_offset: 0x0000_C5A2,
            expect_bytes: vec![0x55, 0x46],
            patch_bytes: vec![0x7D, 0x46],
        },
        PatchChunk {
            id: "uac1_fu2_src_addr".to_owned(),
            xcod_offset: 0x0000_C5A4,
            expect_bytes: vec![0x93, 0x85, 0x85, 0x79],
            patch_bytes: vec![0x93, 0x85, 0xC5, 0xC9],
        },
        PatchChunk {
            id: "uac1_fu2_as_dst".to_owned(),
            xcod_offset: 0x0000_C5BA,
            expect_bytes: vec![0x13, 0x05, 0x54, 0x01],
            patch_bytes: vec![0x13, 0x05, 0xF4, 0x01],
        },
        PatchChunk {
            id: "uac1_fu2_as_alt0_ifnum".to_owned(),
            xcod_offset: 0x0000_C5C4,
            expect_bytes: vec![0xA3, 0x0B, 0x24, 0x01],
            patch_bytes: vec![0xA3, 0x00, 0x24, 0x03],
        },
        PatchChunk {
            id: "uac1_fu2_as_alt1_ifnum".to_owned(),
            xcod_offset: 0x0000_C5C8,
            expect_bytes: vec![0x23, 0x00, 0x24, 0x03],
            patch_bytes: vec![0x23, 0x05, 0x24, 0x03],
        },
        PatchChunk {
            id: "uac1_fu2_as_alt2_ifnum".to_owned(),
            xcod_offset: 0x0000_C5CC,
            expect_bytes: vec![0x23, 0x0A, 0x24, 0x05],
            patch_bytes: vec![0x23, 0x0F, 0x24, 0x05],
        },
        PatchChunk {
            id: "uac1_fu2_cursor_advance".to_owned(),
            xcod_offset: 0x0000_C5D4,
            expect_bytes: vec![0x13, 0x04, 0x64, 0x08],
            patch_bytes: vec![0x13, 0x04, 0x04, 0x09],
        },
        PatchChunk {
            id: "uac1_fu2_ac_wtotal".to_owned(),
            xcod_offset: 0x0000_C62A,
            expect_bytes: vec![0xD5, 0x47],
            patch_bytes: vec![0xFD, 0x47],
        },
    ]
}

fn required_caves_for_profile(profile: PatchProfileId) -> Vec<String> {
    let mut caves: Vec<String> = ["R1", "C1", "C2", "C3", "C5", "M1", "M2", "M3", "M4", "M5"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    if matches!(profile, PatchProfileId::V2Full | PatchProfileId::V2Debug) {
        caves.extend(["R0", "C4", "C6", "C8"].into_iter().map(str::to_owned));
    }
    if matches!(profile, PatchProfileId::V2Debug) {
        caves.push("C7".to_owned());
    }
    caves
}

fn detect_xres_silent_pack(xres: &[u8]) -> bool {
    let Ok(entries) = parse_xres(xres) else {
        return false;
    };
    XRES_SILENT_PROMPT_TARGETS.iter().all(|target_name| {
        entries.iter().any(|entry| {
            entry.name == *target_name
                && entry.flash_addr == XRES_SILENT_TARGET_FLASH_ADDR
                && entry.size == XRES_SILENT_TARGET_SIZE as usize
        })
    })
}

fn detect_fot_profile(info: &FotInspection, path: &str, xcod: &[u8]) -> DetectedFotProfile {
    if info.known_official_version.as_deref() == Some("1.2.5") {
        return DetectedFotProfile::Stock125;
    }
    let lower = path.to_ascii_lowercase();
    if lower.contains("v2-debug") {
        return DetectedFotProfile::V2Debug;
    }
    if lower.contains("v2-full") {
        return DetectedFotProfile::V2Full;
    }
    if lower.contains("v2-lite") {
        return DetectedFotProfile::V2Lite;
    }
    if xcod
        .get(0x0000_C58A..0x0000_C58E)
        .is_some_and(|slice| slice == [0x93, 0x07, 0xD0, 0x03])
    {
        return DetectedFotProfile::V2Lite;
    }
    if info.known_official_version.is_some() {
        return DetectedFotProfile::Stock125;
    }
    DetectedFotProfile::Unknown
}

fn extract_file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map_or_else(|| path.to_owned(), str::to_owned)
}

fn write_bytes_atomically(path: &Path, data: &[u8]) -> Result<(), CommandError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CommandError::internal(format!(
                "创建离线固件输出目录 `{}` 失败：{err}",
                parent.display()
            ))
        })?;
    }
    let mut tmp_name = path
        .file_name()
        .map_or_else(|| "patched.fot".into(), ToOwned::to_owned);
    tmp_name.push(format!(".tmp.{}", std::process::id()));
    let tmp_path = path.with_file_name(tmp_name);

    let write_res = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(data)?;
        file.sync_all()
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(CommandError::internal(format!(
            "写入离线固件临时文件 `{}` 失败：{err}",
            tmp_path.display()
        )));
    }

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        let fallback_res = (|| -> std::io::Result<()> {
            let mut dst = File::create(path)?;
            dst.write_all(data)?;
            dst.sync_all()
        })();
        let _ = fs::remove_file(&tmp_path);
        fallback_res.map_err(|write_err| {
            CommandError::internal(format!(
                "落盘离线固件 `{}` 失败（rename: {rename_err}; fallback: {write_err}）",
                path.display()
            ))
        })?;
    }
    Ok(())
}

/// 严格按 E-10 与全量 CRC-16/XRES 门禁校验磁盘 `.fot` 文件；任何失败均 Fail-Closed 拒绝。
pub fn inspect_fot_file_command(path: &str) -> Result<PatchFotInspectDto, CommandError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(CommandError::fot_validation_failed(
            "固件文件路径不能为空",
            Some(json!({
                "reason": "invalid_size",
                "actualBytes": 0,
                "expectedBytes": FOT_SIZE,
            })),
        ));
    }

    let bytes = fs::read(trimmed).map_err(|err| {
        CommandError::fot_validation_failed(
            format!("无法读取固件文件 `{trimmed}`：{err}"),
            Some(json!({ "reason": "fot_io_error" })),
        )
    })?;

    let info = inspect_fot(&bytes)?;
    let image = unpack_fot(&bytes)?;
    let xres_silent_pack = detect_xres_silent_pack(&image.xres);
    let detected_profile = detect_fot_profile(&info, trimmed, &image.xcod);

    Ok(PatchFotInspectDto {
        path: trimmed.to_owned(),
        file_name: extract_file_name(trimmed),
        size_bytes: info.size_bytes,
        magic_valid: true,
        boot_tag: info.boot_tag,
        rom_product_id: format!("0x{:08X}", info.rom_product_id),
        crc_valid: info.integrity_ok,
        sha256: info.fot_sha256,
        detected_profile,
        xres_silent_pack,
        valid: info.integrity_ok,
        rejection_reason: None,
    })
}

/// 基于官方 `1.2.5` 基线 `.fot` 调用 `mm3a_fot::apply_patch_bundle` 执行 6 重静态安全门禁构建离线补丁固件。
pub fn build_offline_patch_fot_command(
    req: &BuildPatchFotRequest,
    output_dir: &Path,
) -> Result<PatchFotInspectDto, CommandError> {
    let baseline_path = req.baseline_fot_path.trim();
    if baseline_path.is_empty() {
        return Err(CommandError::fot_validation_failed(
            "请先提供官方基线 MM3A-1.2.5.fot 路径",
            Some(json!({
                "reason": "invalid_size",
                "actualBytes": 0,
                "expectedBytes": FOT_SIZE,
            })),
        ));
    }
    let lower_path = baseline_path.to_ascii_lowercase();
    if let Some(tok) = FORBIDDEN_WIRED_OTA_TOKENS
        .iter()
        .copied()
        .find(|tok| lower_path.contains(tok))
    {
        return Err(CommandError::fot_validation_failed(
            format!("安全阻断：拒绝包含永久禁用有线刷机标识 `{tok}` 的参数（勘误 E-15）"),
            Some(json!({
                "reason": "forbidden_command",
                "cmd": tok,
            })),
        ));
    }

    let baseline_bytes = fs::read(baseline_path).map_err(|err| {
        CommandError::fot_validation_failed(
            format!("无法读取官方基线固件 `{baseline_path}`：{err}"),
            Some(json!({ "reason": "fot_io_error" })),
        )
    })?;

    // 门禁前置校验：E-10、大小、魔数、ROM PID、全量 CRC-16 与 XRES。
    let baseline_info = inspect_fot(&baseline_bytes)?;

    let spec = PatchBundleSpec {
        profile_id: req.profile.as_str().to_owned(),
        v2_profile_id: req.profile.v2_profile_id(),
        baseline_sha256: baseline_info.fot_sha256,
        required_caves: required_caves_for_profile(req.profile),
        patches: canonical_module_a_chunks(),
        enable_xres_silent_pack: req.xres_silent_pack,
    };

    let artifact = apply_patch_bundle(&baseline_bytes, &spec)?;
    let verified = inspect_fot(&artifact.fot_bytes)?;

    let suffix = if artifact.xres_silent_pack_applied {
        "-silent"
    } else {
        ""
    };
    let file_name = format!("MM3A-1.2.5-{}{suffix}.fot", req.profile.as_str());
    let out_path = output_dir.join(&file_name);
    write_bytes_atomically(&out_path, &artifact.fot_bytes)?;

    Ok(PatchFotInspectDto {
        path: out_path.display().to_string(),
        file_name,
        size_bytes: verified.size_bytes,
        magic_valid: true,
        boot_tag: verified.boot_tag,
        rom_product_id: format!("0x{:08X}", verified.rom_product_id),
        crc_valid: verified.integrity_ok,
        sha256: artifact.output_sha256,
        detected_profile: req.profile.into_detected(),
        xres_silent_pack: artifact.xres_silent_pack_applied,
        valid: verified.integrity_ok,
        rejection_reason: None,
    })
}

// ============================================================================
// ACM8625S 受控 I2C 地址解析与护栏验证（委托 `mm3a_core::debug_guard`）
// ============================================================================

/// 严格解析双数字功放 I2C 地址字符串（仅接受 `0x58` 主右箱与 `0x5C` 副左箱）。
pub fn parse_acm_bus_address(bus_address: &str) -> Result<u8, CommandError> {
    let trimmed = bus_address.trim();
    let hex_part = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    let addr = u8::from_str_radix(hex_part, 16).map_err(|_| {
        CommandError::invalid_args(
            format!(
                "非法 ACM8625S I2C 地址 `{trimmed}`：仅允许 0x{ACM8625S_ADDR_MASTER_RIGHT:02X}（主右箱）或 0x{ACM8625S_ADDR_SLAVE_LEFT:02X}（副左箱）"
            ),
            Some(json!({
                "reason": "acm_i2c_debug_guard",
                "busAddress": trimmed,
            })),
        )
    })?;
    if !is_allowed_acm_addr(addr) {
        return Err(CommandError::invalid_args(
            format!(
                "非法 ACM8625S I2C 地址 0x{addr:02X}：仅允许 0x{ACM8625S_ADDR_MASTER_RIGHT:02X}（主右箱）或 0x{ACM8625S_ADDR_SLAVE_LEFT:02X}（副左箱）"
            ),
            Some(json!({
                "reason": "acm_i2c_debug_guard",
                "busAddress": format!("0x{addr:02X}"),
            })),
        ));
    }
    Ok(addr)
}

/// 校验单字节 `ACM8625S` I2C 读取参数（地址、页号、偏移白名单）。
pub fn validate_acm_single_read(bus_address: &str, page: u8, reg: u8) -> Result<u8, CommandError> {
    let addr = parse_acm_bus_address(bus_address)?;
    validate_acm_i2c_read(addr, page, reg, 1)?;
    Ok(addr)
}

/// 校验单字节 `ACM8625S` I2C 写入参数（严禁非法地址、分频区、DRC 区与 Page 0x04 单路反相）。
pub fn validate_acm_single_write(
    bus_address: &str,
    page: u8,
    reg: u8,
    value: u8,
) -> Result<u8, CommandError> {
    let addr = parse_acm_bus_address(bus_address)?;
    validate_acm_i2c_write(addr, page, reg, &[value])?;
    Ok(addr)
}

pub fn format_acm_register_snapshot(
    addr: u8,
    page: u8,
    reg: u8,
    value: u8,
    is_write: bool,
) -> I2cRegisterSnapshotDto {
    let bus_address = format!("0x{addr:02X}");
    let channel_label = if addr == ACM8625S_ADDR_MASTER_RIGHT {
        "Right / Master".to_owned()
    } else {
        "Left / Slave".to_owned()
    };
    let reg_hex = format!("0x{reg:02X}");
    let value_hex = format!("0x{value:02X}");
    let decoded = if is_write {
        format!("Written {value_hex} (Page 0x{page:02X})")
    } else {
        format!("Readback Page 0x{page:02X} {reg_hex}")
    };
    I2cRegisterSnapshotDto {
        bus_address,
        channel_label,
        reg_hex: reg_hex.clone(),
        name: format!("PAGE_{page:02X} / REG_{reg_hex}"),
        value_hex,
        decoded,
    }
}

// ============================================================================
// 水月雨官方社区桥接（委托 `mm3a-community` + `CredentialStore`）
// ============================================================================

struct CommunityCache {
    session: CommunitySessionDto,
    presets: Vec<CommunityPresetRemoteDto>,
}

/// 线程安全的水月雨官方社区会话与 PEQ 桥接器。
///
/// 凭据一律交由 `CredentialStore`（生产环境 `IsolatedFileCredentialStore` `0o600`）托管，
/// 内存中仅缓存脱敏 `account_hint` 与过期时间戳，绝不存储或输出明文密码/Token。
pub struct CommunityBridge {
    credential_store: Arc<dyn CredentialStore>,
    api_base_override: Option<String>,
    cache: Mutex<CommunityCache>,
}

impl CommunityBridge {
    pub fn new(credential_store: Arc<dyn CredentialStore>) -> Self {
        Self::with_api_base(credential_store, None)
    }

    pub fn with_api_base(
        credential_store: Arc<dyn CredentialStore>,
        api_base_override: Option<String>,
    ) -> Self {
        let initial_session = restore_session_from_store(credential_store.as_ref());
        Self {
            credential_store,
            api_base_override,
            cache: Mutex::new(CommunityCache {
                session: initial_session,
                presets: Vec::new(),
            }),
        }
    }

    fn build_client(&self, region: CommunityRegionDto) -> Result<CommunityClient, CommandError> {
        let mut cfg = CommunityClientConfig::for_region(region.to_community_region());
        cfg.credential_store = Some(Arc::clone(&self.credential_store));
        if let Some(base) = &self.api_base_override {
            cfg.community_api_base = Some(base.clone());
        }
        Ok(CommunityClient::with_config(cfg)?)
    }

    fn lock_cache(&self) -> Result<std::sync::MutexGuard<'_, CommunityCache>, CommandError> {
        self.cache
            .lock()
            .map_err(|_| CommandError::internal("社区会话缓存锁已损坏"))
    }

    /// 读取当前社区会话状态（优先与持久化 `CredentialStore` 同步，严禁暴露 Token）。
    pub fn get_session(&self) -> Result<CommunitySessionDto, CommandError> {
        let mut cache = self.lock_cache()?;
        if !cache.session.signed_in {
            let restored = restore_session_from_store(self.credential_store.as_ref());
            if restored.signed_in {
                cache.session = restored;
            }
        }
        Ok(cache.session.clone())
    }

    /// 登录水月雨官方社区并通过 `CredentialStore` 持久化脱敏会话令牌。
    pub async fn login(
        &self,
        req: CommunityLoginRequest,
    ) -> Result<CommunitySessionDto, CommandError> {
        let account = req.account.trim();
        let secret = req.secret.trim();
        if account.is_empty() || secret.is_empty() {
            return Err(CommandError::invalid_args(
                "请输入水月雨社区账号以及密码或验证码",
                Some(json!({ "reason": "community_credentials_required" })),
            ));
        }

        let client = self.build_client(req.region)?;
        let tokens = client
            .login(&AccountLoginRequest {
                account: account.to_owned(),
                password: secret.to_owned(),
            })
            .await?;

        let hint = mask_account_hint(account);
        let session = CommunitySessionDto {
            signed_in: true,
            region: req.region,
            account_hint: Some(hint.clone()),
            nickname: Some(hint),
            expires_at_epoch_sec: Some(tokens.expires_at_unix_sec),
        };
        {
            let mut cache = self.lock_cache()?;
            cache.session = session.clone();
        }
        Ok(session)
    }

    /// 退出登录并同步清除本地隔离凭据存储中的所有区域令牌。
    pub async fn logout(&self) -> Result<CommunitySessionDto, CommandError> {
        let current_region = self.lock_cache()?.session.region;
        if let Ok(client) = self.build_client(current_region) {
            let _ = client.restore_session().await;
            let _ = client.logout().await;
        }
        for region in CommunityRegion::ALL {
            let _ = self.credential_store.delete(region);
        }

        let signed_out = CommunitySessionDto {
            signed_in: false,
            region: current_region,
            account_hint: None,
            nickname: None,
            expires_at_epoch_sec: None,
        };
        {
            let mut cache = self.lock_cache()?;
            cache.session = signed_out.clone();
        }
        Ok(signed_out)
    }

    /// 搜索并拉取社区 PEQ 列表，全部经 `sanitize_community_peq_for_mm3a` 钳位至安全范围（E-07）。
    pub async fn list_presets(
        &self,
        query: Option<String>,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let keyword = query.map(|q| q.trim().to_owned()).filter(|q| !q.is_empty());

        let page = client
            .list_peq_configs(&PeqListQuery {
                page: Some(1),
                page_size: Some(COMMUNITY_DEFAULT_PAGE_SIZE),
                keyword,
                model: None,
                tag_id: None,
            })
            .await?;

        let mut presets = Vec::with_capacity(page.list.len());
        for item in &page.list {
            if let Some(dto) = convert_remote_peq_config(item, region) {
                presets.push(dto);
            }
        }
        {
            let mut cache = self.lock_cache()?;
            cache.presets.clone_from(&presets);
        }
        Ok(presets)
    }

    /// 切换社区调音点赞状态（未登录立即返回 `INVALID_ARGS` + `community_auth_required`）。
    pub async fn toggle_like(
        &self,
        preset_id: &str,
    ) -> Result<CommunityLikeResultDto, CommandError> {
        let session = self.get_session()?;
        if !session.signed_in {
            return Err(CommandError::invalid_args(
                "请先登录水月雨官方社区账号后再执行点赞操作",
                Some(json!({ "reason": "community_auth_required" })),
            ));
        }

        let trimmed_id = preset_id.trim();
        if trimmed_id.is_empty() {
            return Err(CommandError::invalid_args(
                "社区调音预设 ID 不能为空",
                Some(json!({ "reason": "community_preset_not_found" })),
            ));
        }

        let client = self.build_client(session.region)?;
        let restored = client.restore_session().await?;
        if restored.is_none() {
            return Err(CommandError::invalid_args(
                "本地社区登录态已过期，请重新登录水月雨官方社区",
                Some(json!({ "reason": "community_auth_required" })),
            ));
        }

        let (currently_liked, current_likes) = {
            let cache = self.lock_cache()?;
            cache
                .presets
                .iter()
                .find(|p| p.id == trimmed_id)
                .map_or((false, 0), |p| (p.liked, p.likes))
        };

        let response_val = if currently_liked {
            client.cancel_peq_like(trimmed_id).await?
        } else {
            client.add_peq_like(trimmed_id).await?
        };
        let next_liked = !currently_liked;
        let updated_like_count = extract_like_count(&response_val).unwrap_or_else(|| {
            if next_liked {
                current_likes.saturating_add(1)
            } else {
                current_likes.saturating_sub(1)
            }
        });

        {
            let mut cache = self.lock_cache()?;
            if let Some(entry) = cache.presets.iter_mut().find(|p| p.id == trimmed_id) {
                entry.liked = next_liked;
                entry.likes = updated_like_count;
            }
        }

        Ok(CommunityLikeResultDto {
            liked: next_liked,
            likes: updated_like_count,
        })
    }

    /// 发布 8 段安全 PEQ 调音预设到水月雨官方社区（未登录拒绝，正值 `preGainDb` 强制钳位 `<= 0.0`）。
    #[allow(clippy::too_many_lines)]
    pub async fn publish_preset(
        &self,
        req: PublishPresetRequest,
    ) -> Result<CommunityPresetRemoteDto, CommandError> {
        let session = self.get_session()?;
        if !session.signed_in {
            return Err(CommandError::invalid_args(
                "请先登录水月雨官方社区账号后再执行发布操作",
                Some(json!({ "reason": "community_auth_required" })),
            ));
        }
        let title = req.title.trim();
        if title.is_empty() {
            return Err(CommandError::invalid_args(
                "社区调音标题不能为空",
                Some(json!({ "reason": "community_title_required" })),
            ));
        }
        if req.bands.len() != PEQ_BAND_COUNT {
            return Err(CommandError::invalid_args(
                format!(
                    "社区发布必须包含精确 {PEQ_BAND_COUNT} 段 PEQ，实际为 {}",
                    req.bands.len()
                ),
                Some(json!({
                    "reason": "peq_band_count_invalid",
                    "actualCount": req.bands.len(),
                    "expectedCount": PEQ_BAND_COUNT,
                })),
            ));
        }
        if !req.pre_gain_db.is_finite() {
            return Err(CommandError::invalid_args(
                "preGainDb 必须为有限数值",
                Some(json!({
                    "reason": "pre_gain_out_of_range",
                    "preGainDb": req.pre_gain_db,
                    "minDb": PRE_GAIN_MIN_DB,
                    "maxDb": PRE_GAIN_MAX_DB,
                })),
            ));
        }
        for band in &req.bands {
            hid::validate_peq_band(band).map_err(|err| {
                CommandError::invalid_args(
                    err.to_string(),
                    Some(json!({ "reason": "peq_bands_invalid" })),
                )
            })?;
        }

        let safe_pre_gain = clamp_pre_gain_db(req.pre_gain_db);
        let safe_pre_gain = if safe_pre_gain == 0.0 {
            0.0
        } else {
            safe_pre_gain
        };

        let client = self.build_client(req.region)?;
        let restored = client.restore_session().await?;
        if restored.is_none() {
            return Err(CommandError::invalid_args(
                "本地社区登录态已过期，请重新登录水月雨官方社区",
                Some(json!({ "reason": "community_auth_required" })),
            ));
        }

        let tag = if req.tag.trim().is_empty() {
            "Community".to_owned()
        } else {
            req.tag.trim().to_owned()
        };
        let summary = if req.summary.trim().is_empty() {
            "MM3A Studio 8-band PEQ".to_owned()
        } else {
            req.summary.trim().to_owned()
        };

        let payload = CommunityPeqConfig {
            id: String::new(),
            product_uuid: MM3A_PRODUCT_UUID.to_owned(),
            title: title.to_owned(),
            description: summary.clone(),
            author_name: session
                .nickname
                .clone()
                .or_else(|| session.account_hint.clone())
                .unwrap_or_else(|| "MM3A User".to_owned()),
            tags: vec![tag.clone()],
            pre_gain_db: safe_pre_gain,
            bands: req
                .bands
                .iter()
                .map(|b| CommunityPeqBand {
                    freq_hz: b.freq_hz,
                    q: b.q,
                    gain_db: b.gain_db,
                    filter_type: b.filter_type,
                })
                .collect(),
            likes_count: 0,
            favorites_count: 0,
            comments_count: 0,
        };

        let created_val = client.create_peq_config(&payload).await?;
        let created_id = created_val
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                created_val
                    .get("data")
                    .and_then(|d| d.get("id"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            })
            .map_or_else(|| "community-published".to_owned(), str::to_owned);

        let dto = CommunityPresetRemoteDto {
            id: created_id,
            title: payload.title,
            summary,
            tag,
            author: payload.author_name,
            region: req.region,
            downloads: 0,
            likes: 0,
            liked: false,
            verified: false,
            bands: req.bands,
            pre_gain_db: safe_pre_gain,
        };
        {
            let mut cache = self.lock_cache()?;
            cache.presets.insert(0, dto.clone());
        }
        Ok(dto)
    }
}

fn restore_session_from_store(store: &dyn CredentialStore) -> CommunitySessionDto {
    let Ok(regions) = store.list_regions() else {
        return CommunitySessionDto::default();
    };
    for region in regions {
        if let Ok(Some(creds)) = store.load(region) {
            return CommunitySessionDto {
                signed_in: true,
                region: CommunityRegionDto::from_community_region(creds.region),
                account_hint: creds.account_hint.clone(),
                nickname: creds.account_hint,
                expires_at_epoch_sec: Some(creds.tokens.expires_at_unix_sec),
            };
        }
    }
    CommunitySessionDto::default()
}

fn convert_remote_peq_config(
    cfg: &CommunityPeqConfig,
    region: CommunityRegionDto,
) -> Option<CommunityPresetRemoteDto> {
    let sanitized = sanitize_community_peq_for_mm3a(cfg).ok()?;
    let tag = cfg
        .tags
        .first()
        .cloned()
        .unwrap_or_else(|| "Community".to_owned());
    Some(CommunityPresetRemoteDto {
        id: cfg.id.clone(),
        title: cfg.title.clone(),
        summary: cfg.description.clone(),
        tag,
        author: if cfg.author_name.trim().is_empty() {
            "MOONDROP Hub".to_owned()
        } else {
            cfg.author_name.clone()
        },
        region,
        downloads: cfg.favorites_count,
        likes: cfg.likes_count,
        liked: false,
        verified: false,
        bands: pad_peq_bands_to_eight(&sanitized.bands),
        pre_gain_db: sanitized.pre_gain_db,
    })
}

fn extract_like_count(val: &Value) -> Option<u64> {
    val.get("likes")
        .and_then(Value::as_u64)
        .or_else(|| val.get("likeCount").and_then(Value::as_u64))
        .or_else(|| val.get("likesCount").and_then(Value::as_u64))
        .or_else(|| {
            val.get("data")
                .and_then(|d| {
                    d.get("likes")
                        .or_else(|| d.get("likeCount"))
                        .or_else(|| d.get("likesCount"))
                })
                .and_then(Value::as_u64)
        })
}

/// 构造 ISO-8601 UTC 时间戳字符串（零额外外部依赖，避免改动 `Cargo.toml`）。
pub fn current_iso8601_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_unix_secs_iso8601(secs)
}

fn format_unix_secs_iso8601(total_secs: u64) -> String {
    let secs_of_day = total_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant civil_from_days 算法（无外部 chrono/time 依赖）。
    let days = (total_secs / 86_400).cast_signed();
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097).cast_unsigned();
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe.cast_signed() + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// 解析离线构建输出目录默认路径（`app_config_dir/offline-builds` 或临时目录回退）。
pub fn default_offline_builds_dir(config_dir: Option<&Path>) -> PathBuf {
    config_dir.map_or_else(
        || std::env::temp_dir().join("mm3a-studio-offline-builds"),
        |dir| dir.join("offline-builds"),
    )
}
