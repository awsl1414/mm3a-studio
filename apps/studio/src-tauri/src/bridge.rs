//! 真实核心桥接模块：委托 `mm3a-protocol`（`AutoEQ` / APO）、`mm3a-fot`（`.fot` 校验与离线构建）、
//! `mm3a-community`（多区域账号与安全凭据存储）与 `mm3a-core::debug_guard`（ACM8625S I2C 护栏）。
//!
//! 生产路径严禁任何 `unsafe`、`unwrap()`、`expect()`、`panic!`，严禁静默吞错或明文输出凭据。

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
#[cfg(any(desktop, test))]
use std::fs::File;
#[cfg(any(desktop, test))]
use std::io::Write as _;
use std::path::{Path, PathBuf};
#[cfg(any(desktop, test))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mm3a_community::{
    AccountEmailRegisterRequest, AccountLoginRequest, CommunityClient, CommunityClientConfig,
    CommunityCommentCreateRequest, CommunityPeqBand, CommunityPeqConfig, CommunityRegion,
    CredentialStore, PeqConfigType, PeqListQuery, PeqOrderType, mask_account_hint,
    sanitize_community_peq_for_mm3a,
};
#[cfg(any(desktop, test))]
use mm3a_core::{
    ACM8625S_ADDR_MASTER_RIGHT, ACM8625S_ADDR_SLAVE_LEFT, is_allowed_acm_addr,
    validate_acm_i2c_read, validate_acm_i2c_write,
};
use mm3a_fot::{FOT_SIZE, detect_fot_profile_from_bytes, inspect_fot};
#[cfg(any(desktop, test))]
use mm3a_fot::{apply_patch_bundle, builtin_patch_bundle};
use mm3a_protocol::constants::{
    MM3A_PRODUCT_UUID, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, PEQ_GAIN_MAX_DB, PRE_GAIN_MAX_DB,
    PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, FilterType, FrPoint, PeqBand, ProtocolError, clamp_pre_gain_db,
    format_apo_text, hid, parse_apo_peq_all_enabled, solve_autoeq, solve_autoeq_with_target_points,
};
use serde_json::{Value, json};

use crate::dto::{
    ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, CommunityAuthMode, CommunityCommentDto,
    CommunityFavoriteResultDto, CommunityLikeResultDto, CommunityLoginRequest,
    CommunityPresetPageDto, CommunityPresetRemoteDto, CommunityRegionDto, CommunityRegisterRequest,
    CommunityRegisterResultDto, CommunitySessionDto, CommunityTagDto, DetectedFotProfile,
    FrPointDto, OfficialFrCatalogDto, PatchFotInspectDto, PublishPresetRequest,
    ReferenceCurveCatalogItemDto,
};
#[cfg(any(desktop, test))]
use crate::dto::{BuildPatchFotRequest, I2cRegisterSnapshotDto};
use crate::error::CommandError;

const DEFAULT_PEQ_FREQS_HZ: [u16; PEQ_BAND_COUNT] =
    [62, 125, 250, 500, 1_000, 2_500, 6_000, 12_000];
const DEFAULT_PEQ_EXT_FREQS_HZ: [u16; PEQ_BAND_COUNT_MAX] = [
    25, 40, 55, 63, 80, 100, 125, 160, 200, 250, 350, 500, 800, 1_250, 2_500, 4_500, 8_000, 14_000,
];
const AUTOEQ_MIN_POINTS: usize = 2;
const AUTOEQ_MIN_MAX_BOOST_DB: f32 = 0.0;
const COMMUNITY_DEFAULT_PAGE_SIZE: u32 = 20;
const COMMUNITY_MAX_PAGE_SIZE: u32 = 100;
const COMMUNITY_COMMENT_MAX_CHARS: usize = 500;
const COMMUNITY_PEQ_FILE_MAX_CONCURRENCY: usize = 6;
const COMMUNITY_PEQ_FILE_TIMEOUT: Duration = Duration::from_secs(6);
const COMMUNITY_PEQ_FILE_CACHE_LIMIT: usize = 512;
const COMMUNITY_AVATAR_CACHE_LIMIT: usize = 128;
const COMMUNITY_AVATAR_PREFETCH_LIMIT: usize = 24;
const COMMUNITY_AVATAR_TIMEOUT: Duration = Duration::from_secs(4);
const COMMUNITY_PROFILE_TIMEOUT: Duration = Duration::from_secs(8);
#[cfg(any(desktop, test))]
const FORBIDDEN_WIRED_OTA_TOKENS: [&str; 7] = [
    "usb_hid_ota",
    "usb_msc_scsi_ota",
    "msc_0xf0",
    "hid_0x3a",
    "wired_ota",
    "0x3a",
    "0xf0",
];

/// 将频段列表补齐为目标长度 `target_len`（`1..=18`），空余槽位标记为 `FilterType::Off`。
pub fn pad_peq_bands(active: &[PeqBand], target_len: usize) -> Vec<PeqBand> {
    let clamped_len = target_len.clamp(1, PEQ_BAND_COUNT_MAX);
    (0..clamped_len)
        .map(|idx| {
            #[allow(clippy::cast_possible_truncation)]
            let slot = idx as u8;
            if let Some(band) = active.get(idx) {
                PeqBand {
                    index: slot,
                    ..*band
                }
            } else {
                let default_freq = if clamped_len <= PEQ_BAND_COUNT {
                    DEFAULT_PEQ_FREQS_HZ[idx]
                } else {
                    DEFAULT_PEQ_EXT_FREQS_HZ[idx]
                };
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

/// 将少于 8 段的频段列表补齐为固定 8 段（社区兼容预设用）。
pub fn pad_peq_bands_to_eight(active: &[PeqBand]) -> Vec<PeqBand> {
    pad_peq_bands(active, PEQ_BAND_COUNT)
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
#[allow(clippy::too_many_lines)]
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
    let requested_bands = req.band_count.unwrap_or(PEQ_BAND_COUNT);
    if requested_bands == 0 || requested_bands > PEQ_BAND_COUNT_MAX {
        return Err(CommandError::invalid_args(
            format!(
                "AutoEQ 目标频段数必须在 1..={PEQ_BAND_COUNT_MAX} 之间，实际为 {requested_bands}"
            ),
            Some(json!({
                "reason": "peq_band_count_invalid",
                "actualCount": requested_bands,
                "expectedCount": PEQ_BAND_COUNT_MAX,
            })),
        ));
    }
    let options = AutoEqOptions {
        sample_rate_hz,
        max_boost_db: req.max_boost_db,
        band_count: requested_bands,
        min_freq_hz: req.min_freq_hz,
        max_freq_hz: req.max_freq_hz,
    };
    let custom_target_points: Option<Vec<FrPoint>> = req
        .custom_target_points
        .as_deref()
        .filter(|pts| !pts.is_empty())
        .map(|pts| {
            pts.iter()
                .map(|p| FrPoint {
                    freq_hz: p.freq_hz,
                    spl_db: p.spl_db,
                })
                .collect()
        });
    let solve_result = if let Some(target_pts) = custom_target_points.as_deref() {
        solve_autoeq_with_target_points(&points, target_pts, &options)
    } else {
        solve_autoeq(&points, req.target_curve.into_protocol(), &options)
    };
    let solution = solve_result.map_err(|err| match err {
        ProtocolError::InvalidParameter {
            field: "measured", ..
        } => CommandError::invalid_args(
            err.to_string(),
            Some(json!({
                "reason": "autoeq_insufficient_points",
                "pointCount": points.len(),
            })),
        ),
        ProtocolError::InvalidParameter {
            field: "target_curve",
            ..
        } => CommandError::invalid_args(
            err.to_string(),
            Some(json!({
                "reason": "autoeq_invalid_target_curve",
                "pointCount": custom_target_points.as_ref().map_or(0, Vec::len),
            })),
        ),
        ProtocolError::InvalidParameter {
            field: "options.min_freq_hz" | "options.max_freq_hz",
            ..
        }
        | ProtocolError::NonFiniteValue {
            field: "options.min_freq_hz" | "options.max_freq_hz",
        } => CommandError::invalid_args(
            err.to_string(),
            Some(json!({
                "reason": "autoeq_invalid_freq_range",
                "minFreqHz": req.min_freq_hz,
                "maxFreqHz": req.max_freq_hz,
            })),
        ),
        other => CommandError::from(other),
    })?;

    let mut safe_pre_gain = clamp_pre_gain_db(solution.recommended_pre_gain_db);
    if safe_pre_gain == 0.0 {
        safe_pre_gain = 0.0;
    }

    Ok(AutoEqSolveResult {
        bands: pad_peq_bands(&solution.bands, requested_bands),
        recommended_pre_gain_db: safe_pre_gain,
        rms_error_before_db: solution.rms_error_before_db,
        rms_error_after_db: solution.rms_error_after_db,
        point_count: points.len(),
        target_curve: req.target_curve,
    })
}

/// 委托 `mm3a_protocol::apo::parse_apo_peq_with_limit` 按设备能力上限（`1..=18`）导入 Equalizer APO / REW 文本并执行 E-07 防削波钳位。
pub fn import_apo_text_command(
    text: &str,
    max_bands: usize,
) -> Result<ApoImportResult, CommandError> {
    if text.trim().is_empty() {
        return Err(CommandError::invalid_args(
            "Equalizer APO / REW 文本不能为空",
            Some(json!({ "reason": "apo_empty_document" })),
        ));
    }
    let effective_limit = max_bands.clamp(1, PEQ_BAND_COUNT_MAX);

    let doc = parse_apo_peq_all_enabled(text).map_err(|err| {
        CommandError::invalid_args(
            err.to_string(),
            Some(json!({ "reason": "apo_parse_error" })),
        )
    })?;

    if doc.bands.len() > effective_limit {
        return Err(CommandError::invalid_args(
            format!(
                "启用滤波器段数 {} 超过当前设备硬件上限 {effective_limit} 段（拒绝静默截断）",
                doc.bands.len()
            ),
            Some(json!({
                "reason": "peq_band_count_invalid",
                "actualCount": doc.bands.len(),
                "expectedCount": effective_limit,
                "maxBands": effective_limit,
            })),
        ));
    }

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
    let (bands_vec, safe_pre_gain) =
        doc.to_safe_mm3a_peq_with_limit(effective_limit)
            .map_err(|err| {
                CommandError::invalid_args(
                    err.to_string(),
                    Some(json!({ "reason": "apo_parse_error" })),
                )
            })?;
    let clamped_positive_preamp = doc.preamp_db.is_some_and(|v| v > PRE_GAIN_MAX_DB);
    let safe_pre_gain_db = clamp_pre_gain_db(safe_pre_gain);

    Ok(ApoImportResult {
        bands: bands_vec,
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

/// 委托 `mm3a_protocol::apo::format_apo_text` 导出 Equalizer APO / REW 文本（支持 `1..=18` 段，严格校验 `preGainDb <= 0.0`）。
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
    if bands.is_empty() || bands.len() > PEQ_BAND_COUNT_MAX {
        return Err(CommandError::invalid_args(
            format!(
                "导出 APO 允许 1..={PEQ_BAND_COUNT_MAX} 个频段，实际传入 {} 个",
                bands.len()
            ),
            Some(json!({
                "reason": "peq_band_count_invalid",
                "actualCount": bands.len(),
                "expectedCount": PEQ_BAND_COUNT_MAX,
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

fn map_detected_fot_profile(profile: Option<&str>) -> DetectedFotProfile {
    match profile {
        Some("stock-1.2.5") => DetectedFotProfile::Stock125,
        Some("v2-lite") => DetectedFotProfile::V2Lite,
        Some("v2-full") => DetectedFotProfile::V2Full,
        Some("v2-debug") => DetectedFotProfile::V2Debug,
        _ => DetectedFotProfile::Unknown,
    }
}

fn extract_file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map_or_else(|| path.to_owned(), str::to_owned)
}

#[cfg(any(desktop, test))]
static ATOMIC_WRITE_SEQ: AtomicU64 = AtomicU64::new(0);

/// 生成进程内单调递增的唯一临时落盘路径（`.tmp.<pid>.<seq>`），防止并发原子写碰撞。
#[cfg(any(desktop, test))]
pub(crate) fn next_atomic_temp_path(path: &Path) -> PathBuf {
    let seq = ATOMIC_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = path
        .file_name()
        .map_or_else(|| "patched.fot".into(), ToOwned::to_owned);
    tmp_name.push(format!(".tmp.{}.{seq}", std::process::id()));
    path.with_file_name(tmp_name)
}

#[cfg(any(desktop, test))]
pub(crate) fn write_bytes_atomically(path: &Path, data: &[u8]) -> Result<(), CommandError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CommandError::internal(format!(
                "创建离线固件输出目录 `{}` 失败：{err}",
                parent.display()
            ))
        })?;
    }
    let tmp_path = next_atomic_temp_path(path);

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
    let (raw_profile, xres_silent_pack) = detect_fot_profile_from_bytes(&bytes)?;
    let detected_profile = map_detected_fot_profile(raw_profile);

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
#[cfg(any(desktop, test))]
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

    // 门禁前置校验：E-10、大小、魔数、ROM PID、全量 CRC-16 与 XRES，并强制锁定官方 1.2.5 基线。
    let baseline_info = inspect_fot(&baseline_bytes)?;
    if baseline_info.known_official_version.as_deref() != Some("1.2.5") {
        return Err(CommandError::fot_validation_failed(
            "离线补丁构建仅接受官方 MM3A-1.2.5.fot 基线固件（已按 manifest.json SHA-256 强制锁定）",
            Some(json!({
                "reason": "baseline_version_mismatch",
                "expectedVersion": "1.2.5",
                "detectedVersion": baseline_info.known_official_version,
                "actualSha256": baseline_info.fot_sha256,
            })),
        ));
    }

    let bundle = builtin_patch_bundle(req.profile.as_str(), req.xres_silent_pack)?;
    let artifact = apply_patch_bundle(&baseline_bytes, &bundle)?;

    let suffix = if artifact.xres_silent_pack_applied {
        "-silent"
    } else {
        ""
    };
    let file_name = format!("MM3A-1.2.5-{}{suffix}.fot", req.profile.as_str());
    let out_path = output_dir.join(&file_name);
    write_bytes_atomically(&out_path, &artifact.fot_bytes)?;

    // 写出后从磁盘回读复验，确保落盘内容与内存产物完全一致且字节级档位识别吻合。
    let persisted_bytes = fs::read(&out_path).map_err(|err| {
        CommandError::internal(format!(
            "回读刚生成的离线固件 `{}` 失败：{err}",
            out_path.display()
        ))
    })?;
    let verified = inspect_fot(&persisted_bytes)?;
    let (raw_profile, xres_silent_pack) = detect_fot_profile_from_bytes(&persisted_bytes)?;
    let detected_profile = map_detected_fot_profile(raw_profile);

    Ok(PatchFotInspectDto {
        path: out_path.display().to_string(),
        file_name,
        size_bytes: verified.size_bytes,
        magic_valid: true,
        boot_tag: verified.boot_tag,
        rom_product_id: format!("0x{:08X}", verified.rom_product_id),
        crc_valid: verified.integrity_ok,
        sha256: verified.fot_sha256,
        detected_profile,
        xres_silent_pack,
        valid: verified.integrity_ok,
        rejection_reason: None,
    })
}

// ============================================================================
// ACM8625S 受控 I2C 地址解析与护栏验证（委托 `mm3a_core::debug_guard`）
// ============================================================================

/// 严格解析双数字功放 I2C 地址字符串（仅接受 `0x58` 主右箱与 `0x5C` 副左箱）。
#[cfg(any(desktop, test))]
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
#[cfg(any(desktop, test))]
pub fn validate_acm_single_read(bus_address: &str, page: u8, reg: u8) -> Result<u8, CommandError> {
    let addr = parse_acm_bus_address(bus_address)?;
    validate_acm_i2c_read(addr, page, reg, 1)?;
    Ok(addr)
}

/// 校验单字节 `ACM8625S` I2C 写入参数（严禁非法地址、分频区、DRC 区与 Page 0x04 单路反相）。
#[cfg(any(desktop, test))]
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

#[cfg(any(desktop, test))]
pub fn format_acm_register_snapshot(
    addr: u8,
    page: u8,
    reg: u8,
    value: u8,
    is_write: bool,
) -> I2cRegisterSnapshotDto {
    let bus_address = format!("0x{addr:02X}");
    let channel_label = if addr == ACM8625S_ADDR_MASTER_RIGHT {
        "右声道 · 主箱".to_owned()
    } else {
        "左声道 · 副箱".to_owned()
    };
    let page_hex = format!("0x{page:02X}");
    let reg_hex = format!("0x{reg:02X}");
    let value_hex = format!("0x{value:02X}");
    let decoded = if is_write {
        format!("已写入 {value_hex}（Page {page_hex} 偏移 {reg_hex}）")
    } else {
        format!("实读 Page {page_hex} 偏移 {reg_hex}")
    };
    I2cRegisterSnapshotDto {
        bus_address,
        channel_label,
        page_hex: Some(page_hex),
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
    favorites: Vec<CommunityPresetRemoteDto>,
    /// 按静态 CDN `file` 路径缓存已下载并解析的 PEQ 频段，避免刷新/翻页重复下载。
    peq_files: HashMap<String, Vec<CommunityPeqBand>>,
    /// 有界头像缓存（最多 128 条 `key -> data URL` + FIFO 淘汰顺序），避免反复下载同一作者头像。
    avatars: HashMap<String, String>,
    avatar_order: VecDeque<String>,
}

impl CommunityCache {
    fn insert_avatar(&mut self, key: String, data_url: String) {
        if let Some(slot) = self.avatars.get_mut(&key) {
            *slot = data_url;
            return;
        }
        while self.avatars.len() >= COMMUNITY_AVATAR_CACHE_LIMIT {
            if let Some(oldest) = self.avatar_order.pop_front() {
                self.avatars.remove(&oldest);
            } else {
                self.avatars.clear();
                break;
            }
        }
        self.avatar_order.push_back(key.clone());
        self.avatars.insert(key, data_url);
    }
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
        // 冷启动阶段不阻塞探测 OS Keyring，由首次会话读取或延迟后台任务在 spawn_blocking 中恢复。
        Self {
            credential_store,
            api_base_override,
            cache: Mutex::new(CommunityCache {
                session: CommunitySessionDto::default(),
                presets: Vec::new(),
                favorites: Vec::new(),
                peq_files: HashMap::new(),
                avatars: HashMap::new(),
                avatar_order: VecDeque::new(),
            }),
        }
    }

    fn build_client(&self, region: CommunityRegionDto) -> Result<CommunityClient, CommandError> {
        let mut cfg = CommunityClientConfig::for_region(region.to_community_region());
        cfg.credential_store = Some(Arc::clone(&self.credential_store));
        if let Some(base) = &self.api_base_override {
            cfg.community_api_base = Some(base.clone());
            cfg.catalog_api_base = Some(base.clone());
            cfg.cdn_base = Some(base.clone());
        }
        Ok(CommunityClient::with_config(cfg)?)
    }

    fn lock_cache(&self) -> Result<std::sync::MutexGuard<'_, CommunityCache>, CommandError> {
        self.cache
            .lock()
            .map_err(|_| CommandError::internal("社区会话缓存锁已损坏"))
    }

    /// 异步读取本地缓存的社区会话；未命中时先释放 `cache` 互斥锁，再在 `spawn_blocking` 中访问 OS Keyring 恢复。
    async fn get_cached_session(&self) -> Result<CommunitySessionDto, CommandError> {
        {
            let cache = self.lock_cache()?;
            if cache.session.signed_in {
                return Ok(cache.session.clone());
            }
        }
        let store = Arc::clone(&self.credential_store);
        let restored =
            tokio::task::spawn_blocking(move || restore_session_from_store(store.as_ref()))
                .await
                .map_err(|err| {
                    CommandError::internal(format!("异步恢复社区会话任务异常：{err}"))
                })?;

        let mut cache = self.lock_cache()?;
        if !cache.session.signed_in && restored.signed_in {
            cache.session = restored;
        }
        Ok(cache.session.clone())
    }

    /// 供冷启动延迟后台任务预热 OS Keychain 社区凭据缓存，避免阻塞启动首帧。
    pub async fn warm_up_session(&self) {
        let _ = self.get_cached_session().await;
    }

    /// 读取当前社区会话状态；已登录时尝试调用 `/api/v2/account/mine` 丰富账号资料并代理拉取头像，
    /// 网络失败时不破坏既有登录态，安全降级返回本地持久化字段。
    pub async fn get_session(&self) -> Result<CommunitySessionDto, CommandError> {
        let mut session = self.get_cached_session().await?;
        if !session.signed_in {
            return Ok(session);
        }

        if let Ok(client) = self.build_client(session.region)
            && matches!(client.restore_session().await, Ok(Some(_)))
        {
            if let Ok(Ok(profile)) =
                tokio::time::timeout(COMMUNITY_PROFILE_TIMEOUT, client.get_account_profile()).await
            {
                if profile.username.is_some() {
                    session.username = profile.username;
                }
                if let Some(nick) = profile.nickname {
                    session.nickname = Some(nick);
                } else if session.nickname.is_none() {
                    session.nickname = session
                        .username
                        .clone()
                        .or_else(|| session.account_hint.clone());
                }
                if profile.user_uuid.is_some() {
                    session.user_uuid = profile.user_uuid;
                }
                if profile.email.is_some() {
                    session.email = profile.email;
                }
                if profile.bio.is_some() {
                    session.bio = profile.bio;
                }
                if let Some(pic) = profile.profile_pic {
                    if session.avatar_url.as_deref() != Some(pic.as_str()) {
                        session.avatar_data_url = None;
                    }
                    session.avatar_url = Some(pic);
                }
            }

            if let Some(avatar_url) = session.avatar_url.clone()
                && session.avatar_data_url.is_none()
                && let Ok(data_url) = self.fetch_avatar_with_client(&client, &avatar_url).await
            {
                session.avatar_data_url = Some(data_url);
            }
        }

        {
            let mut cache = self.lock_cache()?;
            cache.session = session.clone();
        }
        Ok(session)
    }

    /// 登录水月雨官方社区并通过 `CredentialStore` 持久化脱敏会话令牌。
    pub async fn login(
        &self,
        req: CommunityLoginRequest,
    ) -> Result<CommunitySessionDto, CommandError> {
        if req.auth_mode == CommunityAuthMode::Code {
            return Err(CommandError::invalid_args(
                "水月雨官方社区暂未开放独立验证码登录接口，请使用密码登录",
                Some(json!({
                    "reason": "community_code_login_unsupported",
                    "authMode": "code",
                })),
            ));
        }

        let account = req.account.trim();
        let secret = req.secret.trim();
        if account.is_empty() || secret.is_empty() {
            return Err(CommandError::invalid_args(
                "请输入水月雨社区账号以及密码或验证码",
                Some(json!({ "reason": "community_credentials_required" })),
            ));
        }

        let client = self.build_client(req.region)?;
        let outcome = client
            .login_with_profile(&AccountLoginRequest {
                account: account.to_owned(),
                password: secret.to_owned(),
            })
            .await?;

        let hint = mask_account_hint(account);
        let nickname = outcome
            .display_name()
            .map(str::to_owned)
            .or_else(|| Some(hint.clone()));
        let avatar_data_url = match outcome.profile_pic.as_deref() {
            Some(path) => self.fetch_avatar_with_client(&client, path).await.ok(),
            None => None,
        };
        let session = CommunitySessionDto {
            signed_in: true,
            region: req.region,
            account_hint: Some(hint),
            nickname,
            expires_at_epoch_sec: Some(outcome.tokens.expires_at_unix_sec),
            username: outcome.username,
            user_uuid: outcome.user_uuid,
            email: outcome.email,
            bio: None,
            avatar_url: outcome.profile_pic,
            avatar_data_url,
            published_count: None,
            favorites_count: None,
        };
        {
            let mut cache = self.lock_cache()?;
            cache.session = session.clone();
        }
        Ok(session)
    }

    /// 发送水月雨官方社区注册用邮箱验证码（`POST /api/v1/email/send`，无 CAPTCHA）。
    pub async fn send_email_code(
        &self,
        region: CommunityRegionDto,
        email: &str,
    ) -> Result<(), CommandError> {
        let client = self.build_client(region)?;
        client.send_email_verification_code(email).await?;
        Ok(())
    }

    /// 应用内提交邮箱验证码注册水月雨官方社区账号（`POST /api/v2/account` 或 `/api/v2/account/global`）。
    pub async fn register(
        &self,
        req: CommunityRegisterRequest,
    ) -> Result<CommunityRegisterResultDto, CommandError> {
        let client = self.build_client(req.region)?;
        let register_req = AccountEmailRegisterRequest {
            username: req.username,
            email: req.email,
            password: req.password,
            code: req.code,
        };
        let validated = register_req.validate()?;
        let _ = client.register_with_email(&validated).await?;
        Ok(CommunityRegisterResultDto {
            region: req.region,
            username: validated.username,
            email_hint: mask_account_hint(&validated.email),
        })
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
            region: current_region,
            ..CommunitySessionDto::default()
        };
        {
            let mut cache = self.lock_cache()?;
            cache.session = signed_out.clone();
            cache.favorites.clear();
        }
        Ok(signed_out)
    }

    /// 搜索并按服务端维度排序拉取 MM3A 社区 PEQ 分页列表，并发下载静态 CDN PEQ `.txt` 文件与作者头像，
    /// 并经 `sanitize_community_peq_for_mm3a` 钳位至安全范围（勘误 E-07）。
    pub async fn list_presets(
        &self,
        query: Option<String>,
        tag_id: Option<String>,
        page: Option<u32>,
        page_size: Option<u32>,
        sort: Option<String>,
        featured_only: Option<bool>,
    ) -> Result<CommunityPresetPageDto, CommandError> {
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let keyword = query.map(|q| q.trim().to_owned()).filter(|q| !q.is_empty());
        let normalized_tag_id = tag_id
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty());
        let page_index = page.unwrap_or(1).max(1);
        let page_limit = page_size
            .unwrap_or(COMMUNITY_DEFAULT_PAGE_SIZE)
            .clamp(1, COMMUNITY_MAX_PAGE_SIZE);
        let order_type = map_sort_mode_to_order_type(sort.as_deref());
        let config_type = if featured_only.unwrap_or(false) {
            Some(PeqConfigType::Star)
        } else {
            None
        };

        let mut mm3a_query = PeqListQuery::for_mm3a()
            .with_page(page_index, page_limit)
            .with_keyword(keyword.clone())
            .with_order(order_type, true);
        mm3a_query.tag_id.clone_from(&normalized_tag_id);
        mm3a_query.config_type = config_type;
        let mut page_resp = client.list_peq_configs(&mm3a_query).await?;

        // 若第 1 页带关键词在 MM3A 范围内未命中，尝试回退全站关键词搜索（后续仍按 <=8 段硬件上限与 E-07 门禁过滤）。
        if page_resp.list.is_empty() && page_index == 1 && keyword.is_some() {
            let mut fallback_query = PeqListQuery::default()
                .with_page(page_index, page_limit)
                .with_keyword(keyword)
                .with_order(order_type, true);
            fallback_query.tag_id = normalized_tag_id;
            fallback_query.config_type = config_type;
            if let Ok(fallback) = client.list_peq_configs(&fallback_query).await {
                page_resp = fallback;
            }
        }

        let raw_list_len = page_resp.list.len();
        let presets = self
            .hydrate_peq_list(&client, &page_resp.list, region, false)
            .await?;
        let total = page_resp.total.max(presets.len() as u64);
        let loaded_up_to = u64::from(page_index).saturating_mul(u64::from(page_limit));
        let has_more = raw_list_len > 0 && loaded_up_to < total;

        {
            let mut cache = self.lock_cache()?;
            if page_index == 1 {
                cache.presets.clone_from(&presets);
            } else {
                let existing: HashSet<String> =
                    cache.presets.iter().map(|item| item.id.clone()).collect();
                for item in &presets {
                    if !existing.contains(&item.id) {
                        cache.presets.push(item.clone());
                    }
                }
            }
        }
        Ok(CommunityPresetPageDto {
            items: presets,
            total,
            page: page_index,
            page_size: page_limit,
            has_more,
        })
    }

    /// 递增社区 PEQ 下载/应用次数（`PATCH /api/v2/peq-configs/{id}/addDownloadCount`）。
    pub async fn record_download(&self, preset_id: &str) -> Result<(), CommandError> {
        let trimmed_id = preset_id.trim();
        if trimmed_id.is_empty() {
            return Err(CommandError::invalid_args(
                "社区调音预设 ID 不能为空",
                Some(json!({ "reason": "community_preset_not_found" })),
            ));
        }
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let _ = client.add_peq_download_count(trimmed_id).await?;
        {
            let mut cache = self.lock_cache()?;
            let cache = &mut *cache;
            for entry in cache
                .presets
                .iter_mut()
                .chain(cache.favorites.iter_mut())
                .filter(|p| p.id == trimmed_id)
            {
                entry.downloads = entry.downloads.saturating_add(1);
            }
        }
        Ok(())
    }

    async fn hydrate_peq_list(
        &self,
        client: &CommunityClient,
        items: &[CommunityPeqConfig],
        region: CommunityRegionDto,
        force_favorited: bool,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        let (resolved_files_res, resolved_avatars) = tokio::join!(
            self.fetch_missing_peq_files(client, items),
            self.prefetch_author_avatars(client, items),
        );
        let resolved_files = resolved_files_res?;

        let mut presets = Vec::with_capacity(items.len());
        for item in items {
            let mut candidate = item.clone();
            if candidate.bands.is_empty() {
                if let Some(file_path) = candidate.file.as_deref() {
                    if let Some(bands) = resolved_files.get(file_path) {
                        candidate.bands.clone_from(bands);
                    } else {
                        // 单个损坏或超时的 CDN PEQ 文件直接跳过，不影响整页其余预设展示。
                        continue;
                    }
                } else {
                    continue;
                }
            }
            if candidate.bands.is_empty() {
                continue;
            }
            let author_avatar_data_url = candidate
                .author_avatar
                .as_deref()
                .and_then(|key| resolved_avatars.get(key).cloned());
            if let Some(mut dto) =
                convert_remote_peq_config(&candidate, region, author_avatar_data_url)
            {
                if force_favorited {
                    dto.favorited = true;
                }
                presets.push(dto);
            }
        }
        Ok(presets)
    }

    async fn fetch_avatar_with_client(
        &self,
        client: &CommunityClient,
        path_or_url: &str,
    ) -> Result<String, CommandError> {
        let trimmed = path_or_url.trim();
        if trimmed.is_empty() {
            return Err(CommandError::invalid_args(
                "头像路径或 URL 不能为空",
                Some(json!({ "reason": "community_invalid_args" })),
            ));
        }
        if let Some(cached) = self.lock_cache()?.avatars.get(trimmed).cloned() {
            return Ok(cached);
        }
        let data_url = client.fetch_avatar_data_url(trimmed).await?;
        {
            let mut cache = self.lock_cache()?;
            cache.insert_avatar(trimmed.to_owned(), data_url.clone());
        }
        Ok(data_url)
    }

    async fn prefetch_author_avatars(
        &self,
        client: &CommunityClient,
        items: &[CommunityPeqConfig],
    ) -> HashMap<String, String> {
        let keys: Vec<String> = items
            .iter()
            .filter_map(|item| {
                item.author_avatar
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .collect();
        self.prefetch_avatar_keys(client, &keys).await
    }

    async fn prefetch_avatar_keys(
        &self,
        client: &CommunityClient,
        raw_keys: &[String],
    ) -> HashMap<String, String> {
        let mut resolved = HashMap::new();
        let mut pending = Vec::new();
        let mut seen = HashSet::new();

        if let Ok(cache) = self.lock_cache() {
            for raw_key in raw_keys {
                let avatar_key = raw_key.trim();
                if avatar_key.is_empty() || avatar_key.starts_with("data:image/") {
                    continue;
                }
                if !seen.insert(avatar_key.to_owned()) {
                    continue;
                }
                if let Some(cached) = cache.avatars.get(avatar_key) {
                    resolved.insert(avatar_key.to_owned(), cached.clone());
                } else if pending.len() < COMMUNITY_AVATAR_PREFETCH_LIMIT {
                    pending.push(avatar_key.to_owned());
                }
            }
        }

        if pending.is_empty() {
            return resolved;
        }

        let semaphore = Arc::new(tokio::sync::Semaphore::new(
            COMMUNITY_PEQ_FILE_MAX_CONCURRENCY,
        ));
        let mut join_set = tokio::task::JoinSet::new();
        for avatar_key in pending {
            let permit_sem = Arc::clone(&semaphore);
            let http_client = client.clone();
            join_set.spawn(async move {
                let Ok(_permit) = permit_sem.acquire_owned().await else {
                    return None;
                };
                let fetched = tokio::time::timeout(
                    COMMUNITY_AVATAR_TIMEOUT,
                    http_client.fetch_avatar_data_url(&avatar_key),
                )
                .await;
                match fetched {
                    Ok(Ok(data_url)) => Some((avatar_key, data_url)),
                    // 单条头像失败静默降级为 None，绝不拖垮整列表展示。
                    _ => None,
                }
            });
        }

        let mut newly_fetched = Vec::new();
        while let Some(joined) = join_set.join_next().await {
            if let Ok(Some((avatar_key, data_url))) = joined {
                resolved.insert(avatar_key.clone(), data_url.clone());
                newly_fetched.push((avatar_key, data_url));
            }
        }

        if !newly_fetched.is_empty()
            && let Ok(mut cache) = self.lock_cache()
        {
            for (avatar_key, data_url) in newly_fetched {
                cache.insert_avatar(avatar_key, data_url);
            }
        }
        resolved
    }

    async fn fetch_missing_peq_files(
        &self,
        client: &CommunityClient,
        items: &[CommunityPeqConfig],
    ) -> Result<HashMap<String, Vec<CommunityPeqBand>>, CommandError> {
        let mut resolved = HashMap::new();
        let mut pending = Vec::new();
        let mut seen = HashSet::new();

        {
            let cache = self.lock_cache()?;
            for item in items {
                if !item.bands.is_empty() {
                    continue;
                }
                let Some(file_path) = item
                    .file
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                if !seen.insert(file_path.to_owned()) {
                    continue;
                }
                if let Some(cached) = cache.peq_files.get(file_path) {
                    resolved.insert(file_path.to_owned(), cached.clone());
                } else {
                    pending.push(file_path.to_owned());
                }
            }
        }

        if pending.is_empty() {
            return Ok(resolved);
        }

        let semaphore = Arc::new(tokio::sync::Semaphore::new(
            COMMUNITY_PEQ_FILE_MAX_CONCURRENCY,
        ));
        let mut join_set = tokio::task::JoinSet::new();

        for file_path in pending {
            let permit_sem = Arc::clone(&semaphore);
            let http_client = client.clone();
            join_set.spawn(async move {
                let Ok(_permit) = permit_sem.acquire_owned().await else {
                    return None;
                };
                let fetched = tokio::time::timeout(
                    COMMUNITY_PEQ_FILE_TIMEOUT,
                    http_client.fetch_peq_file(&file_path),
                )
                .await;
                match fetched {
                    Ok(Ok(bands)) if !bands.is_empty() => Some((file_path, bands)),
                    _ => None,
                }
            });
        }

        let mut newly_fetched = Vec::new();
        while let Some(joined) = join_set.join_next().await {
            if let Ok(Some((file_path, bands))) = joined {
                resolved.insert(file_path.clone(), bands.clone());
                newly_fetched.push((file_path, bands));
            }
        }

        if !newly_fetched.is_empty() {
            let mut cache = self.lock_cache()?;
            if cache.peq_files.len().saturating_add(newly_fetched.len())
                > COMMUNITY_PEQ_FILE_CACHE_LIMIT
            {
                cache.peq_files.clear();
            }
            for (file_path, bands) in newly_fetched {
                cache.peq_files.insert(file_path, bands);
            }
        }

        Ok(resolved)
    }

    /// 构造已恢复认证会话的客户端，未登录或凭据缺失时统一返回 `community_auth_required`。
    async fn require_authenticated_client(
        &self,
        action_hint: &str,
    ) -> Result<(CommunitySessionDto, CommunityClient), CommandError> {
        let session = self.get_cached_session().await?;
        if !session.signed_in {
            return Err(CommandError::invalid_args(
                format!("请先登录水月雨官方社区账号后再执行{action_hint}"),
                Some(json!({ "reason": "community_auth_required" })),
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
        Ok((session, client))
    }

    /// 切换社区调音点赞状态（未登录立即返回 `INVALID_ARGS` + `community_auth_required`）。
    pub async fn toggle_like(
        &self,
        preset_id: &str,
    ) -> Result<CommunityLikeResultDto, CommandError> {
        let (_, client) = self.require_authenticated_client("点赞操作").await?;

        let trimmed_id = preset_id.trim();
        if trimmed_id.is_empty() {
            return Err(CommandError::invalid_args(
                "社区调音预设 ID 不能为空",
                Some(json!({ "reason": "community_preset_not_found" })),
            ));
        }

        let (currently_liked, current_likes) = {
            let cache = self.lock_cache()?;
            cache
                .presets
                .iter()
                .chain(cache.favorites.iter())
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
            let cache = &mut *cache;
            for entry in cache
                .presets
                .iter_mut()
                .chain(cache.favorites.iter_mut())
                .filter(|p| p.id == trimmed_id)
            {
                entry.liked = next_liked;
                entry.likes = updated_like_count;
            }
        }

        Ok(CommunityLikeResultDto {
            liked: next_liked,
            likes: updated_like_count,
        })
    }

    /// 切换社区调音收藏状态（未登录立即返回 `INVALID_ARGS` + `community_auth_required`）。
    pub async fn toggle_favorite(
        &self,
        preset_id: &str,
    ) -> Result<CommunityFavoriteResultDto, CommandError> {
        let (_, client) = self.require_authenticated_client("收藏操作").await?;

        let trimmed_id = preset_id.trim();
        if trimmed_id.is_empty() {
            return Err(CommandError::invalid_args(
                "社区调音预设 ID 不能为空",
                Some(json!({ "reason": "community_preset_not_found" })),
            ));
        }

        let (currently_favorited, current_favorites) = {
            let cache = self.lock_cache()?;
            cache
                .presets
                .iter()
                .find(|p| p.id == trimmed_id)
                .or_else(|| cache.favorites.iter().find(|p| p.id == trimmed_id))
                .map_or((false, 0), |p| (p.favorited, p.favorites_count))
        };

        let response_val = if currently_favorited {
            client.cancel_peq_favorite(trimmed_id).await?
        } else {
            client.add_peq_favorite(trimmed_id).await?
        };
        let next_favorited = !currently_favorited;
        let raw_favorites = extract_favorite_count(&response_val).unwrap_or_else(|| {
            if next_favorited {
                current_favorites.saturating_add(1)
            } else {
                current_favorites.saturating_sub(1)
            }
        });
        let updated_favorites = if next_favorited {
            raw_favorites.max(1)
        } else {
            raw_favorites
        };

        {
            let mut cache = self.lock_cache()?;
            for entry in cache.presets.iter_mut().filter(|p| p.id == trimmed_id) {
                entry.favorited = next_favorited;
                entry.favorites_count = updated_favorites;
            }
            if next_favorited {
                if let Some(entry) = cache.favorites.iter_mut().find(|p| p.id == trimmed_id) {
                    entry.favorited = true;
                    entry.favorites_count = updated_favorites;
                }
                if let Some(count) = cache.session.favorites_count.as_mut() {
                    *count = count.saturating_add(1);
                }
            } else {
                cache.favorites.retain(|p| p.id != trimmed_id);
                if let Some(count) = cache.session.favorites_count.as_mut() {
                    *count = count.saturating_sub(1);
                }
            }
        }

        Ok(CommunityFavoriteResultDto {
            favorited: next_favorited,
            favorites_count: updated_favorites,
        })
    }

    /// 获取当前用户收藏的社区 PEQ 列表（`GET /api/v2/peq-config-favorites/list`）。
    pub async fn list_favorites(&self) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        let (session, client) = self.require_authenticated_client("查看云端收藏").await?;
        let page = client.list_peq_favorites().await?;
        let presets = self
            .hydrate_peq_list(&client, &page.list, session.region, true)
            .await?;
        let total = if page.total > 0 {
            u32::try_from(page.total).unwrap_or(u32::MAX)
        } else {
            u32::try_from(presets.len()).unwrap_or(u32::MAX)
        };
        {
            let mut cache = self.lock_cache()?;
            cache.favorites.clone_from(&presets);
            cache.session.favorites_count = Some(total);
            let fav_ids: HashSet<&str> = presets.iter().map(|p| p.id.as_str()).collect();
            for entry in &mut cache.presets {
                if fav_ids.contains(entry.id.as_str()) {
                    entry.favorited = true;
                }
            }
        }
        Ok(presets)
    }

    /// 获取当前用户发布的社区 PEQ 列表（`GET /api/v2/peq-configs/mine`）。
    pub async fn list_my_presets(&self) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        let (session, client) = self.require_authenticated_client("查看我的发布").await?;
        let page = client.list_my_peq_configs().await?;
        let presets = self
            .hydrate_peq_list(&client, &page.list, session.region, false)
            .await?;
        let total = if page.total > 0 {
            u32::try_from(page.total).unwrap_or(u32::MAX)
        } else {
            u32::try_from(presets.len()).unwrap_or(u32::MAX)
        };
        {
            let mut cache = self.lock_cache()?;
            cache.session.published_count = Some(total);
        }
        Ok(presets)
    }

    /// 删除我发布的社区 PEQ 配置（`DELETE /api/v2/peq-configs/{id}`）。
    pub async fn delete_preset(&self, preset_id: &str) -> Result<(), CommandError> {
        let (_, client) = self.require_authenticated_client("删除预设").await?;
        let trimmed_id = preset_id.trim();
        if trimmed_id.is_empty() {
            return Err(CommandError::invalid_args(
                "社区调音预设 ID 不能为空",
                Some(json!({ "reason": "community_preset_not_found" })),
            ));
        }
        let _ = client.delete_peq_config(trimmed_id).await?;
        {
            let mut cache = self.lock_cache()?;
            cache.presets.retain(|p| p.id != trimmed_id);
            cache.favorites.retain(|p| p.id != trimmed_id);
            if let Some(count) = cache.session.published_count.as_mut() {
                *count = count.saturating_sub(1);
            }
        }
        Ok(())
    }

    /// 拉取社区 PEQ 标签目录（`GET /api/v2/peq-config-tags/list`），按 `sortOrder` 稳定升序返回。
    pub async fn list_tags(&self) -> Result<Vec<CommunityTagDto>, CommandError> {
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let mut items = client.list_peq_tag_items().await?;
        items.sort_by_key(|item| item.sort_order);
        Ok(items
            .into_iter()
            .map(|item| CommunityTagDto {
                uuid: item.uuid,
                title: item.title,
                tag_type: item.tag_type,
            })
            .collect())
    }

    /// 获取指定社区调音预设的评论列表（匿名可读，`GET /api/v2/peq-config-comments/all`）。
    pub async fn list_comments(
        &self,
        preset_id: &str,
    ) -> Result<Vec<CommunityCommentDto>, CommandError> {
        let trimmed_id = preset_id.trim();
        if trimmed_id.is_empty() {
            return Err(CommandError::invalid_args(
                "社区调音预设 ID 不能为空",
                Some(json!({ "reason": "community_preset_not_found" })),
            ));
        }

        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let comments = client.list_peq_comments_typed(trimmed_id).await?;

        let raw_avatar_keys: Vec<String> = comments
            .iter()
            .filter_map(|item| item.avatar_url.clone())
            .collect();
        let resolved_avatars = self.prefetch_avatar_keys(&client, &raw_avatar_keys).await;

        let mut dtos = Vec::with_capacity(comments.len());
        for (idx, item) in comments.into_iter().enumerate() {
            let content = item.content.trim().to_owned();
            if content.is_empty() {
                continue;
            }
            let id = if item.id.trim().is_empty() {
                format!("{trimmed_id}-comment-{idx}")
            } else {
                item.id.trim().to_owned()
            };
            let peq_config_id = if item.config_id.trim().is_empty() {
                trimmed_id.to_owned()
            } else {
                item.config_id.trim().to_owned()
            };
            let author = if item.author_name.trim().is_empty() {
                "MOONDROP User".to_owned()
            } else {
                item.author_name.trim().to_owned()
            };
            let avatar_url = item.avatar_url.as_deref().and_then(|raw| {
                let key = raw.trim();
                if key.starts_with("data:image/") {
                    Some(key.to_owned())
                } else {
                    resolved_avatars.get(key).cloned()
                }
            });
            dtos.push(CommunityCommentDto {
                id,
                peq_config_id,
                author,
                avatar_url,
                content,
                created_at_ms: item.created_at_ms,
            });
        }
        Ok(dtos)
    }

    /// 发表社区调音评论（需登录，校验 `1..=500` 字符，成功后同步递增本地缓存评论数）。
    #[allow(clippy::too_many_lines)]
    pub async fn post_comment(
        &self,
        preset_id: &str,
        content: &str,
    ) -> Result<CommunityCommentDto, CommandError> {
        let (session, client) = self.require_authenticated_client("发表评论").await?;

        let trimmed_id = preset_id.trim();
        if trimmed_id.is_empty() {
            return Err(CommandError::invalid_args(
                "社区调音预设 ID 不能为空",
                Some(json!({ "reason": "community_preset_not_found" })),
            ));
        }

        let trimmed_content = content.trim();
        let char_count = trimmed_content.chars().count();
        if char_count == 0 {
            return Err(CommandError::invalid_args(
                "评论内容不能为空",
                Some(json!({ "reason": "community_invalid_args" })),
            ));
        }
        if char_count > COMMUNITY_COMMENT_MAX_CHARS {
            return Err(CommandError::invalid_args(
                format!("评论内容长度不能超过 {COMMUNITY_COMMENT_MAX_CHARS} 个字符"),
                Some(json!({
                    "reason": "community_invalid_args",
                    "maxChars": COMMUNITY_COMMENT_MAX_CHARS,
                    "actualChars": char_count,
                })),
            ));
        }

        let req = CommunityCommentCreateRequest::single(trimmed_id, trimmed_content, 5);
        let created = client.create_peq_comment_typed(&req).await?;

        let now_ms = current_unix_ms();
        let fallback_author = session
            .nickname
            .clone()
            .or_else(|| session.username.clone())
            .or_else(|| session.account_hint.clone())
            .unwrap_or_else(|| "MM3A User".to_owned());

        let (id, peq_config_id, author, raw_avatar, final_content, created_at_ms) = match created {
            Some(item) => (
                if item.id.trim().is_empty() {
                    format!("cmt-{now_ms}")
                } else {
                    item.id.trim().to_owned()
                },
                if item.config_id.trim().is_empty() {
                    trimmed_id.to_owned()
                } else {
                    item.config_id.trim().to_owned()
                },
                if item.author_name.trim().is_empty() {
                    fallback_author
                } else {
                    item.author_name.trim().to_owned()
                },
                item.avatar_url,
                if item.content.trim().is_empty() {
                    trimmed_content.to_owned()
                } else {
                    item.content.trim().to_owned()
                },
                if item.created_at_ms > 0 {
                    item.created_at_ms
                } else {
                    now_ms
                },
            ),
            None => (
                format!("cmt-{now_ms}"),
                trimmed_id.to_owned(),
                fallback_author,
                None,
                trimmed_content.to_owned(),
                now_ms,
            ),
        };

        let avatar_url = match raw_avatar
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) if raw.starts_with("data:image/") => Some(raw.to_owned()),
            Some(raw) => self
                .fetch_avatar_with_client(&client, raw)
                .await
                .ok()
                .or_else(|| session.avatar_data_url.clone()),
            None => session.avatar_data_url.clone(),
        };

        {
            let mut cache = self.lock_cache()?;
            let cache = &mut *cache;
            for entry in cache
                .presets
                .iter_mut()
                .chain(cache.favorites.iter_mut())
                .filter(|p| p.id == trimmed_id)
            {
                entry.comments_count = entry.comments_count.saturating_add(1);
            }
        }

        Ok(CommunityCommentDto {
            id,
            peq_config_id,
            author,
            avatar_url,
            content: final_content,
            created_at_ms,
        })
    }

    #[cfg(test)]
    pub(crate) fn cached_preset_comments_count(&self, preset_id: &str) -> Option<u32> {
        let cache = self.lock_cache().ok()?;
        cache
            .presets
            .iter()
            .chain(cache.favorites.iter())
            .find(|p| p.id == preset_id)
            .map(|p| p.comments_count)
    }

    /// 经 Rust SSRF 白名单与有界缓存代理获取头像 `data:<mime>;base64,...`。
    pub async fn fetch_avatar_data_url(&self, path_or_url: &str) -> Result<String, CommandError> {
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        self.fetch_avatar_with_client(&client, path_or_url).await
    }

    /// 拉取 MM3A 官方原始频响点表与官方参考曲线目录。
    pub async fn fetch_official_fr_catalog(&self) -> Result<OfficialFrCatalogDto, CommandError> {
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let (product, ref_items) = tokio::try_join!(
            client.fetch_mm3a_product(),
            client.list_reference_curve_items()
        )?;

        let mm3a_original_points = match product
            .freq_response
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(fr_path) => {
                let curve = client
                    .fetch_frequency_response_tsv(
                        fr_path,
                        &product.name,
                        Some(product.uuid.clone()),
                    )
                    .await?;
                curve
                    .points
                    .into_iter()
                    .map(|p| FrPointDto {
                        freq_hz: p.freq_hz,
                        spl_db: p.db,
                    })
                    .collect()
            }
            None => Vec::new(),
        };

        let reference_curves = ref_items
            .into_iter()
            .map(|item| ReferenceCurveCatalogItemDto {
                uuid: item.uuid,
                name: item.name,
                file: item.file,
                tags: item.tags,
                source_type: item.source_type,
            })
            .collect();

        Ok(OfficialFrCatalogDto {
            mm3a_original_points,
            reference_curves,
        })
    }

    /// 按官方参考曲线 `file` 路径从静态 CDN 拉取并解析频响采样点表。
    pub async fn fetch_reference_curve_points(
        &self,
        file_path: &str,
    ) -> Result<Vec<FrPointDto>, CommandError> {
        let trimmed = file_path.trim();
        if trimmed.is_empty() {
            return Err(CommandError::invalid_args(
                "参考曲线文件路径不能为空",
                Some(json!({ "reason": "community_invalid_args" })),
            ));
        }
        let region = self.lock_cache()?.session.region;
        let client = self.build_client(region)?;
        let curve = client
            .fetch_frequency_response_tsv(trimmed, trimmed, None)
            .await?;
        Ok(curve
            .points
            .into_iter()
            .map(|p| FrPointDto {
                freq_hz: p.freq_hz,
                spl_db: p.db,
            })
            .collect())
    }

    /// 发布 8 段安全 PEQ 调音预设到水月雨官方社区（未登录拒绝，正值 `preGainDb` 强制钳位 `<= 0.0`）。
    #[allow(clippy::too_many_lines)]
    pub async fn publish_preset(
        &self,
        req: PublishPresetRequest,
    ) -> Result<CommunityPresetRemoteDto, CommandError> {
        let (session, client) = self.require_authenticated_client("发布操作").await?;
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

        let tag = if req.tag.trim().is_empty() {
            "Community".to_owned()
        } else {
            req.tag.trim().to_owned()
        };
        let summary = if req.summary.trim().is_empty() {
            format!("MM3A Studio {}-band PEQ", req.bands.len())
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
            ..CommunityPeqConfig::default()
        };

        let created_val = client.create_peq_config(&payload).await?;
        let created_id =
            extract_created_id(&created_val).unwrap_or_else(|| "community-published".to_owned());

        let dto = CommunityPresetRemoteDto {
            id: created_id,
            title: payload.title,
            summary,
            tag: tag.clone(),
            author: payload.author_name,
            region: session.region,
            downloads: 0,
            likes: 0,
            liked: false,
            verified: false,
            bands: req.bands,
            pre_gain_db: safe_pre_gain,
            tags: vec![tag],
            favorites_count: 0,
            favorited: false,
            comments_count: 0,
            is_featured: false,
            author_avatar_url: session.avatar_url.clone(),
            author_avatar_data_url: session.avatar_data_url.clone(),
            created_at: Some(current_iso8601_utc()),
        };
        {
            let mut cache = self.lock_cache()?;
            cache.presets.insert(0, dto.clone());
            if let Some(count) = cache.session.published_count.as_mut() {
                *count = count.saturating_add(1);
            }
        }
        Ok(dto)
    }
}

fn map_sort_mode_to_order_type(sort: Option<&str>) -> PeqOrderType {
    match sort.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("likes" | "like") => PeqOrderType::Like,
        Some("favorites" | "favorite") => PeqOrderType::Favorite,
        Some("comments" | "comment") => PeqOrderType::Comment,
        Some("recommended" | "rating") => PeqOrderType::Rating,
        _ => PeqOrderType::Download,
    }
}

fn current_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|dur| i64::try_from(dur.as_millis()).ok())
        .unwrap_or(0)
}

fn restore_session_from_store(store: &dyn CredentialStore) -> CommunitySessionDto {
    let Ok(regions) = store.list_regions() else {
        return CommunitySessionDto::default();
    };
    for region in regions {
        if let Ok(Some(creds)) = store.load(region) {
            let nickname = creds.nickname.or_else(|| creds.account_hint.clone());
            return CommunitySessionDto {
                signed_in: true,
                region: CommunityRegionDto::from_community_region(creds.region),
                account_hint: creds.account_hint,
                nickname,
                expires_at_epoch_sec: Some(creds.tokens.expires_at_unix_sec),
                username: None,
                user_uuid: creds.user_uuid,
                email: creds.email,
                bio: None,
                avatar_url: creds.avatar_path,
                avatar_data_url: None,
                published_count: None,
                favorites_count: None,
            };
        }
    }
    CommunitySessionDto::default()
}

/// 解析官方社区网页白名单 URL（仅允许 3 个编译期固定官方域名常量，零用户输入拼接）。
pub const fn resolve_community_web_url(region: CommunityRegionDto) -> &'static str {
    region.official_web_url()
}

/// 在桌面端通过操作系统默认打开器拉起白名单官方水月雨社区网页，并返回实际打开的官方 URL。
pub fn open_community_web_command(region: CommunityRegionDto) -> Result<String, CommandError> {
    let url = resolve_community_web_url(region);
    #[cfg(desktop)]
    {
        use std::process::{Command, Stdio};

        #[cfg(target_os = "linux")]
        let spawn_result = Command::new("xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();

        #[cfg(target_os = "macos")]
        let spawn_result = Command::new("open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();

        #[cfg(target_os = "windows")]
        let spawn_result = Command::new("cmd")
            .args(["/C", "start", "", url])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();

        spawn_result.map_err(|err| {
            CommandError::transport_io(
                format!("无法调用系统浏览器打开水月雨官方社区网页 `{url}`：{err}"),
                Some(json!({
                    "reason": "community_open_web_failed",
                    "url": url,
                })),
            )
        })?;
    }
    Ok(url.to_owned())
}

fn convert_remote_peq_config(
    cfg: &CommunityPeqConfig,
    region: CommunityRegionDto,
    author_avatar_data_url: Option<String>,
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
        downloads: cfg.downloads_count,
        likes: cfg.likes_count,
        liked: cfg.is_liked,
        verified: cfg.is_featured,
        bands: pad_peq_bands_to_eight(&sanitized.bands),
        pre_gain_db: sanitized.pre_gain_db,
        tags: cfg.tags.clone(),
        favorites_count: u32::try_from(cfg.favorites_count).unwrap_or(u32::MAX),
        favorited: cfg.is_favorited,
        comments_count: u32::try_from(cfg.comments_count).unwrap_or(u32::MAX),
        is_featured: cfg.is_featured,
        author_avatar_url: cfg.author_avatar.clone(),
        author_avatar_data_url,
        created_at: cfg.created_at.clone(),
    })
}

fn value_as_flexible_u64(val: &Value) -> Option<u64> {
    if let Some(n) = val.as_u64() {
        return Some(n);
    }
    if let Some(s) = val.as_str() {
        return s.trim().parse::<u64>().ok();
    }
    None
}

fn value_as_flexible_id(val: &Value) -> Option<String> {
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    if let Some(n) = val.as_u64() {
        return Some(n.to_string());
    }
    if let Some(n) = val.as_i64() {
        return Some(n.to_string());
    }
    None
}

fn extract_created_id(val: &Value) -> Option<String> {
    for key in ["uuid", "id"] {
        if let Some(id) = val.get(key).and_then(value_as_flexible_id) {
            return Some(id);
        }
    }
    if let Some(data) = val.get("data") {
        for key in ["uuid", "id"] {
            if let Some(id) = data.get(key).and_then(value_as_flexible_id) {
                return Some(id);
            }
        }
    }
    None
}

fn extract_like_count(val: &Value) -> Option<u64> {
    const KEYS: [&str; 4] = ["likes", "likeCount", "likesCount", "like"];
    for key in KEYS {
        if let Some(count) = val.get(key).and_then(value_as_flexible_u64) {
            return Some(count);
        }
    }
    if let Some(data) = val.get("data") {
        for key in KEYS {
            if let Some(count) = data.get(key).and_then(value_as_flexible_u64) {
                return Some(count);
            }
        }
    }
    None
}

fn extract_favorite_count(val: &Value) -> Option<u32> {
    const KEYS: [&str; 4] = ["favoritesCount", "favoriteCount", "favorites", "favorite"];
    for key in KEYS {
        if let Some(count) = val
            .get(key)
            .and_then(value_as_flexible_u64)
            .and_then(|v| u32::try_from(v).ok())
        {
            return Some(count);
        }
    }
    if let Some(data) = val.get("data") {
        for key in KEYS {
            if let Some(count) = data
                .get(key)
                .and_then(value_as_flexible_u64)
                .and_then(|v| u32::try_from(v).ok())
            {
                return Some(count);
            }
        }
    }
    None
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

/// 解析离线构建输出目录默认路径（L3 可重建缓存 `cache_dir/offline-builds` 或临时目录回退）。
pub fn default_offline_builds_dir(cache_dir: Option<&Path>) -> PathBuf {
    cache_dir.map_or_else(
        || std::env::temp_dir().join("mm3a-studio-offline-builds"),
        |dir| dir.join("offline-builds"),
    )
}
