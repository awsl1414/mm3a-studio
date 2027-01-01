//! `AutoEQ` 房间校准求解、Equalizer APO / REW 文本解析与导出桥接。

use mm3a_protocol::constants::{
    PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, PEQ_GAIN_MAX_DB, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, FilterType, FrPoint, PeqBand, ProtocolError, clamp_pre_gain_db,
    format_apo_text, hid, parse_apo_peq_all_enabled, solve_autoeq, solve_autoeq_with_target_points,
};
use serde_json::json;

use crate::dto::{ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult};
use crate::error::CommandError;

const DEFAULT_PEQ_EXT_FREQS_HZ: [u16; PEQ_BAND_COUNT_MAX] = [
    25, 40, 55, 63, 80, 100, 125, 160, 200, 250, 350, 500, 800, 1_250, 2_500, 4_500, 8_000, 14_000,
];
const AUTOEQ_MIN_POINTS: usize = 2;
const AUTOEQ_MIN_MAX_BOOST_DB: f32 = 0.0;

/// 将频段列表补齐为目标长度 `target_len`（`1..=18`）：
/// 共享槽位 `0..7` 禁止 `FilterType::Off`（勘误 E-20），空余槽位与 `Off` 段均映射为安全平直 `Peaking 1000 Hz, Q=0.75, 0.0 dB`；
/// 仅扩展槽位 `8..17` 空余槽位保留 `FilterType::Off`。
pub fn pad_peq_bands(active: &[PeqBand], target_len: usize) -> Vec<PeqBand> {
    let clamped_len = target_len.clamp(1, PEQ_BAND_COUNT_MAX);
    (0..clamped_len)
        .map(|idx| {
            #[allow(clippy::cast_possible_truncation)]
            let slot = idx as u8;
            if let Some(band) = active.get(idx) {
                mm3a_protocol::types::sanitize_band_for_stock_shared_slot(&PeqBand {
                    index: slot,
                    ..*band
                })
            } else if idx < PEQ_BAND_COUNT {
                mm3a_protocol::types::sanitize_band_for_stock_shared_slot(&PeqBand::off(slot))
            } else {
                let freq_hz = DEFAULT_PEQ_EXT_FREQS_HZ[idx];
                PeqBand {
                    index: slot,
                    freq_hz,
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

fn validate_autoeq_request(
    req: &AutoEqSolveRequest,
) -> Result<(Vec<FrPoint>, usize), CommandError> {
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
    Ok((points, requested_bands))
}

fn map_autoeq_protocol_error(
    err: ProtocolError,
    req: &AutoEqSolveRequest,
    measured_len: usize,
    target_len: usize,
) -> CommandError {
    match err {
        ProtocolError::InvalidParameter {
            field: "measured", ..
        } => CommandError::invalid_args(
            err.to_string(),
            Some(json!({ "reason": "autoeq_insufficient_points", "pointCount": measured_len })),
        ),
        ProtocolError::InvalidParameter {
            field: "target_curve",
            ..
        } => CommandError::invalid_args(
            err.to_string(),
            Some(json!({ "reason": "autoeq_invalid_target_curve", "pointCount": target_len })),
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
    }
}

/// 委托 `mm3a_protocol::autoeq::solve_autoeq` 求解安全房间校准 PEQ，强制 `recommendedPreGainDb <= 0.0`。
pub fn solve_autoeq_command(
    req: &AutoEqSolveRequest,
    default_sample_rate_hz: u32,
) -> Result<AutoEqSolveResult, CommandError> {
    let (points, requested_bands) = validate_autoeq_request(req)?;
    let options = AutoEqOptions {
        sample_rate_hz: f64::from(req.sample_rate_hz.unwrap_or(default_sample_rate_hz).max(1)),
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
    let target_len = custom_target_points.as_ref().map_or(0, Vec::len);
    let solution = solve_result
        .map_err(|err| map_autoeq_protocol_error(err, req, points.len(), target_len))?;

    let clamped = clamp_pre_gain_db(solution.recommended_pre_gain_db);
    Ok(AutoEqSolveResult {
        bands: pad_peq_bands(&solution.bands, requested_bands),
        recommended_pre_gain_db: if clamped == 0.0 { 0.0 } else { clamped },
        rms_error_before_db: solution.rms_error_before_db,
        rms_error_after_db: solution.rms_error_after_db,
        point_count: points.len(),
        target_curve: req.target_curve,
    })
}

/// 委托 `mm3a_protocol::apo` 按设备能力上限（`1..=18`）导入 Equalizer APO / REW 文本并执行 E-07 防削波钳位。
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
    let clamped = clamp_pre_gain_db(safe_pre_gain);
    Ok(ApoImportResult {
        bands: bands_vec,
        raw_preamp_db: doc.preamp_db,
        safe_pre_gain_db: if clamped == 0.0 { 0.0 } else { clamped },
        clamped_positive_preamp: doc.preamp_db.is_some_and(|v| v > PRE_GAIN_MAX_DB),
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
