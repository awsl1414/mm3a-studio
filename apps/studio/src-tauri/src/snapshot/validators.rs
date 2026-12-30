//! PEQ 频段与 `PRE_GAIN` 确定性边界校验（零 I/O，严守勘误 E-07 防削波上限）。

use mm3a_protocol::constants::{
    PEQ_BAND_COUNT_MAX, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB, PEQ_GAIN_MIN_DB,
    PEQ_Q_MAX, PEQ_Q_MIN, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{FilterType, PeqBand};
use serde_json::json;

use crate::error::CommandError;

const PRE_GAIN_ROUNDING_SCALE: f32 = 100.0;

pub(crate) fn validate_peq_band_with_limit(
    band: &PeqBand,
    max_bands: usize,
) -> Result<(), CommandError> {
    let limit = max_bands.clamp(1, PEQ_BAND_COUNT_MAX);
    if usize::from(band.index) >= limit {
        return Err(CommandError::invalid_args(
            format!("PEQ 频段索引越界：期望 0..{limit}，实际 {}", band.index),
            Some(json!({
                "reason": "peq_band_index_out_of_range",
                "index": band.index,
                "bandCount": limit,
            })),
        ));
    }
    if !band.q.is_finite() {
        return Err(CommandError::invalid_args(
            format!("PEQ Q 值无效：{}", band.q),
            Some(json!({
                "reason": "peq_q_out_of_range",
                "q": band.q,
                "minQ": PEQ_Q_MIN,
                "maxQ": PEQ_Q_MAX,
            })),
        ));
    }
    if !band.gain_db.is_finite() {
        return Err(CommandError::invalid_args(
            format!("PEQ 增益无效：{} dB", band.gain_db),
            Some(json!({
                "reason": "peq_gain_out_of_range",
                "gainDb": band.gain_db,
                "minDb": PEQ_GAIN_MIN_DB,
                "maxDb": PEQ_GAIN_MAX_DB,
            })),
        ));
    }
    if band.filter_type == FilterType::Off {
        return Ok(());
    }
    if !(PEQ_FREQ_MIN_HZ..=PEQ_FREQ_MAX_HZ).contains(&band.freq_hz) {
        return Err(CommandError::invalid_args(
            format!(
                "PEQ 频率越界：期望 {PEQ_FREQ_MIN_HZ}..={PEQ_FREQ_MAX_HZ} Hz，实际 {} Hz",
                band.freq_hz
            ),
            Some(json!({
                "reason": "peq_freq_out_of_range",
                "freqHz": band.freq_hz,
                "minHz": PEQ_FREQ_MIN_HZ,
                "maxHz": PEQ_FREQ_MAX_HZ,
            })),
        ));
    }
    if !(PEQ_Q_MIN..=PEQ_Q_MAX).contains(&band.q) {
        return Err(CommandError::invalid_args(
            format!(
                "PEQ Q 值越界：期望 {PEQ_Q_MIN}..={PEQ_Q_MAX}，实际 {}",
                band.q
            ),
            Some(json!({
                "reason": "peq_q_out_of_range",
                "q": band.q,
                "minQ": PEQ_Q_MIN,
                "maxQ": PEQ_Q_MAX,
            })),
        ));
    }
    if !(PEQ_GAIN_MIN_DB..=PEQ_GAIN_MAX_DB).contains(&band.gain_db) {
        return Err(CommandError::invalid_args(
            format!(
                "PEQ 增益越界：期望 {PEQ_GAIN_MIN_DB}..={PEQ_GAIN_MAX_DB} dB，实际 {} dB",
                band.gain_db
            ),
            Some(json!({
                "reason": "peq_gain_out_of_range",
                "gainDb": band.gain_db,
                "minDb": PEQ_GAIN_MIN_DB,
                "maxDb": PEQ_GAIN_MAX_DB,
            })),
        ));
    }
    Ok(())
}

pub(crate) fn validate_pre_gain_db(pre_gain_db: f32) -> Result<f32, CommandError> {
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
    Ok((pre_gain_db * PRE_GAIN_ROUNDING_SCALE).round() / PRE_GAIN_ROUNDING_SCALE)
}

pub(crate) fn validate_and_sort_peq_bands_with_limit(
    bands: Vec<PeqBand>,
    max_bands: usize,
) -> Result<Vec<PeqBand>, CommandError> {
    let limit = max_bands.clamp(1, PEQ_BAND_COUNT_MAX);
    if bands.is_empty() || bands.len() > limit {
        return Err(CommandError::invalid_args(
            format!(
                "原子批量 PEQ 写入仅允许 1..={limit} 个频段，实际为 {}",
                bands.len()
            ),
            Some(json!({
                "reason": "peq_band_count_invalid",
                "actualCount": bands.len(),
                "expectedCount": limit,
            })),
        ));
    }
    let mut seen = [false; PEQ_BAND_COUNT_MAX];
    for band in &bands {
        validate_peq_band_with_limit(band, limit)?;
        let idx = usize::from(band.index);
        if seen[idx] {
            return Err(CommandError::invalid_args(
                format!("PEQ 频段索引重复：Band #{idx}"),
                Some(json!({
                    "reason": "peq_band_index_duplicate",
                    "duplicateIndex": idx,
                })),
            ));
        }
        seen[idx] = true;
    }
    let mut sorted = bands;
    sorted.sort_by_key(|b| b.index);
    Ok(sorted)
}
