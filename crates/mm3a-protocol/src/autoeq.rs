//! 面向 MM3A 的纯 Rust 8 段安全 `AutoEQ` 求解器（零外部数值库依赖）。
//!
//! 对实测频响在对数频率栅格上插值对齐目标曲线，通过残差峰谷放置与坐标下降优化最多 8 段 `PeqBand`，
//! 并结合 `dsp::recommended_pre_gain_db` 输出严格 `<= 0.0 dB` 的防削波余量（勘误 E-07）。

use serde::{Deserialize, Serialize};

use crate::constants::{
    AUTOEQ_DEFAULT_MAX_BOOST_DB, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, AUTOEQ_MAX_Q, AUTOEQ_MIN_GAIN_DB,
    AUTOEQ_MIN_Q, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ,
    PEQ_GAIN_MAX_DB, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use crate::dsp::{BiquadCoeffs, recommended_pre_gain_db};
use crate::error::ProtocolError;
use crate::types::{FilterType, PeqBand};

/// 对数频率优化栅格点数（兼顾精度与毫秒级求解速度）。
const AUTOEQ_GRID_POINTS: usize = 96;
/// 提前收敛的残差峰谷阈值（dB）。
const AUTOEQ_STOP_RESIDUAL_DB: f64 = 0.20;
/// 奈奎斯特保护比例（与 `dsp.rs` 扫频一致）。
const AUTOEQ_NYQUIST_RATIO: f64 = 0.495;
/// 频响曲线最低合法采样点数。
const AUTOEQ_MIN_CURVE_POINTS: usize = 2;
/// 频响曲线单点 SPL 物理有效上限（dB），避免极端有限值在插值与 RMS 平方和时溢出为 `NaN`/`Inf`。
const AUTOEQ_SPL_ABS_LIMIT_DB: f64 = 500.0;
/// 坐标下降全局精炼轮数。
const AUTOEQ_GLOBAL_REFINEMENT_ROUNDS: usize = 2;

/// 单个频响曲线测量或目标参考点。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FrPoint {
    pub freq_hz: f64,
    pub spl_db: f64,
}

/// 内置 4 组官方目标声学参考曲线档位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TargetCurveProfile {
    /// 温和低频增益与自然高频微倾的 Hi-Fi 听音目标。
    Hifi,
    /// 平直近场监听参考目标（0 dB 直线）。
    Monitor,
    /// 电影院低频下潜与中频对白清晰度增强目标。
    Movie,
    /// 人声近场突出、低频干净收敛的播客/人声目标。
    Vocal,
}

const TARGET_MONITOR_POINTS: [FrPoint; 10] = [
    FrPoint {
        freq_hz: 20.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 50.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 100.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 250.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 500.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 1_000.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 2_500.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 5_000.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 10_000.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 20_000.0,
        spl_db: 0.0,
    },
];

const TARGET_HIFI_POINTS: [FrPoint; 10] = [
    FrPoint {
        freq_hz: 20.0,
        spl_db: 2.5,
    },
    FrPoint {
        freq_hz: 50.0,
        spl_db: 2.4,
    },
    FrPoint {
        freq_hz: 100.0,
        spl_db: 1.5,
    },
    FrPoint {
        freq_hz: 200.0,
        spl_db: 0.4,
    },
    FrPoint {
        freq_hz: 500.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 1_000.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 3_000.0,
        spl_db: 0.2,
    },
    FrPoint {
        freq_hz: 8_000.0,
        spl_db: -0.3,
    },
    FrPoint {
        freq_hz: 14_000.0,
        spl_db: -0.8,
    },
    FrPoint {
        freq_hz: 20_000.0,
        spl_db: -1.2,
    },
];

const TARGET_MOVIE_POINTS: [FrPoint; 10] = [
    FrPoint {
        freq_hz: 20.0,
        spl_db: 3.5,
    },
    FrPoint {
        freq_hz: 45.0,
        spl_db: 4.0,
    },
    FrPoint {
        freq_hz: 90.0,
        spl_db: 2.6,
    },
    FrPoint {
        freq_hz: 200.0,
        spl_db: 0.6,
    },
    FrPoint {
        freq_hz: 500.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 1_000.0,
        spl_db: 0.2,
    },
    FrPoint {
        freq_hz: 2_500.0,
        spl_db: 1.2,
    },
    FrPoint {
        freq_hz: 6_000.0,
        spl_db: 0.5,
    },
    FrPoint {
        freq_hz: 12_000.0,
        spl_db: -0.4,
    },
    FrPoint {
        freq_hz: 20_000.0,
        spl_db: -0.8,
    },
];

const TARGET_VOCAL_POINTS: [FrPoint; 10] = [
    FrPoint {
        freq_hz: 20.0,
        spl_db: -2.0,
    },
    FrPoint {
        freq_hz: 60.0,
        spl_db: -1.2,
    },
    FrPoint {
        freq_hz: 150.0,
        spl_db: -0.3,
    },
    FrPoint {
        freq_hz: 400.0,
        spl_db: 0.0,
    },
    FrPoint {
        freq_hz: 1_000.0,
        spl_db: 0.8,
    },
    FrPoint {
        freq_hz: 2_000.0,
        spl_db: 2.2,
    },
    FrPoint {
        freq_hz: 3_500.0,
        spl_db: 2.4,
    },
    FrPoint {
        freq_hz: 6_000.0,
        spl_db: 1.0,
    },
    FrPoint {
        freq_hz: 12_000.0,
        spl_db: -0.5,
    },
    FrPoint {
        freq_hz: 20_000.0,
        spl_db: -1.0,
    },
];

impl TargetCurveProfile {
    /// 返回该目标曲线的参考频响插值点表（按频率严格递增）。
    pub const fn reference_curve(self) -> &'static [FrPoint] {
        match self {
            Self::Hifi => &TARGET_HIFI_POINTS,
            Self::Monitor => &TARGET_MONITOR_POINTS,
            Self::Movie => &TARGET_MOVIE_POINTS,
            Self::Vocal => &TARGET_VOCAL_POINTS,
        }
    }
}

/// `AutoEQ` 求解器参数。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct AutoEqOptions {
    pub sample_rate_hz: f64,
    pub max_boost_db: f32,
    pub band_count: usize,
    #[serde(default)]
    pub min_freq_hz: Option<f64>,
    #[serde(default)]
    pub max_freq_hz: Option<f64>,
}

impl Default for AutoEqOptions {
    fn default() -> Self {
        Self {
            sample_rate_hz: AUTOEQ_DEFAULT_SAMPLE_RATE_HZ,
            max_boost_db: AUTOEQ_DEFAULT_MAX_BOOST_DB,
            band_count: PEQ_BAND_COUNT,
            min_freq_hz: None,
            max_freq_hz: None,
        }
    }
}

/// `AutoEQ` 求解结果（附带拟合前后 RMS 误差与防削波 `PRE_GAIN` 余量）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct AutoEqSolution {
    pub bands: Vec<PeqBand>,
    pub recommended_pre_gain_db: f32,
    pub rms_error_before_db: f32,
    pub rms_error_after_db: f32,
}

/// 使用内置 4 组官方目标曲线之一求解安全 8 段 MM3A PEQ。
pub fn solve_autoeq(
    measured: &[FrPoint],
    target: TargetCurveProfile,
    options: &AutoEqOptions,
) -> Result<AutoEqSolution, ProtocolError> {
    solve_autoeq_with_target_points(measured, target.reference_curve(), options)
}

/// 使用自定义目标频响点表求解安全 8 段 MM3A PEQ。
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]
pub fn solve_autoeq_with_target_points(
    measured: &[FrPoint],
    target_curve: &[FrPoint],
    options: &AutoEqOptions,
) -> Result<AutoEqSolution, ProtocolError> {
    validate_autoeq_options(options)?;
    let meas_sorted = sanitize_curve("measured", measured)?;
    let tgt_sorted = sanitize_curve("target_curve", target_curve)?;

    let opt_min_f = options
        .min_freq_hz
        .unwrap_or_else(|| f64::from(PEQ_FREQ_MIN_HZ));
    let opt_max_f = options
        .max_freq_hz
        .unwrap_or_else(|| f64::from(PEQ_FREQ_MAX_HZ));
    let min_f = f64::from(PEQ_FREQ_MIN_HZ)
        .max(opt_min_f)
        .max(meas_sorted[0].freq_hz)
        .max(tgt_sorted[0].freq_hz);
    let max_f = f64::from(PEQ_FREQ_MAX_HZ)
        .min(opt_max_f)
        .min(options.sample_rate_hz * AUTOEQ_NYQUIST_RATIO)
        .min(meas_sorted[meas_sorted.len() - 1].freq_hz)
        .min(tgt_sorted[tgt_sorted.len() - 1].freq_hz);

    if !min_f.is_finite() || !max_f.is_finite() || max_f <= min_f {
        return Err(ProtocolError::InvalidParameter {
            field: "measured",
            reason: format!(
                "实测频响与目标曲线在有效音频带内无重叠区间（min={min_f:.1} Hz, max={max_f:.1} Hz）"
            ),
        });
    }

    let freq_lo = clamp_freq_hz(min_f.ceil()).min(clamp_freq_hz(max_f));
    let freq_hi = clamp_freq_hz(max_f.floor()).max(freq_lo);

    let grid_freqs = build_log_grid(min_f, max_f, AUTOEQ_GRID_POINTS);
    let meas_grid: Vec<f64> = grid_freqs
        .iter()
        .map(|&f| interpolate_log_freq(&meas_sorted, f))
        .collect();
    let tgt_grid: Vec<f64> = grid_freqs
        .iter()
        .map(|&f| interpolate_log_freq(&tgt_sorted, f))
        .collect();

    // 对齐平均声压级偏移，避免用 PEQ 频段浪费在整体音量差上。
    let mean_diff: f64 = meas_grid
        .iter()
        .zip(&tgt_grid)
        .map(|(m, t)| t - m)
        .sum::<f64>()
        / grid_freqs.len() as f64;
    let desired: Vec<f64> = meas_grid
        .iter()
        .zip(&tgt_grid)
        .map(|(m, t)| (t - m) - mean_diff)
        .collect();

    let rms_before = rms(&desired);
    let mut bands: Vec<PeqBand> = Vec::with_capacity(options.band_count);
    let mut combined = vec![0.0_f64; grid_freqs.len()];
    let mut band_responses: Vec<Vec<f64>> = Vec::with_capacity(options.band_count);

    for slot in 0..options.band_count {
        let mut worst_idx = 0_usize;
        let mut worst_actionable = 0.0_f64;
        for (i, (&des, &cur)) in desired.iter().zip(&combined).enumerate() {
            let actionable = (des - cur)
                .clamp(
                    f64::from(AUTOEQ_MIN_GAIN_DB),
                    f64::from(options.max_boost_db),
                )
                .abs();
            if actionable > worst_actionable {
                worst_actionable = actionable;
                worst_idx = i;
            }
        }
        if worst_actionable < AUTOEQ_STOP_RESIDUAL_DB {
            break;
        }

        let residual_val = desired[worst_idx] - combined[worst_idx];
        let init_gain = (residual_val as f32).clamp(AUTOEQ_MIN_GAIN_DB, options.max_boost_db);
        if init_gain.abs() < 0.1 {
            break;
        }
        let init_q = estimate_initial_q(&grid_freqs, &desired, &combined, worst_idx);
        let init_freq = clamp_freq_hz_in_range(grid_freqs[worst_idx], freq_lo, freq_hi);
        let candidate = PeqBand {
            index: slot as u8,
            freq_hz: init_freq,
            q: init_q,
            gain_db: init_gain,
            filter_type: FilterType::Peaking,
        };

        let (best_band, best_resp) = optimize_single_band(
            candidate,
            &grid_freqs,
            &desired,
            &combined,
            options.sample_rate_hz,
            options.max_boost_db,
            freq_lo,
            freq_hi,
        );

        let before_rms = rms_diff(&desired, &combined);
        let trial_combined: Vec<f64> = combined
            .iter()
            .zip(&best_resp)
            .map(|(c, r)| c + r)
            .collect();
        let after_rms = rms_diff(&desired, &trial_combined);
        if after_rms + 1e-4 >= before_rms {
            break;
        }

        combined = trial_combined;
        bands.push(best_band);
        band_responses.push(best_resp);
    }

    // 多轮坐标下降全局精炼，消除频段间耦合误差。
    for _ in 0..AUTOEQ_GLOBAL_REFINEMENT_ROUNDS {
        for idx in 0..bands.len() {
            let mut others = vec![0.0_f64; grid_freqs.len()];
            for (c, (b_resp, out)) in combined
                .iter()
                .zip(band_responses[idx].iter().zip(others.iter_mut()))
            {
                *out = *c - *b_resp;
            }
            let (refined, new_resp) = optimize_single_band(
                bands[idx],
                &grid_freqs,
                &desired,
                &others,
                options.sample_rate_hz,
                options.max_boost_db,
                freq_lo,
                freq_hi,
            );
            let old_rms = rms_diff(&desired, &combined);
            let trial_combined: Vec<f64> =
                others.iter().zip(&new_resp).map(|(o, r)| o + r).collect();
            if rms_diff(&desired, &trial_combined) < old_rms {
                bands[idx] = refined;
                band_responses[idx] = new_resp;
                combined = trial_combined;
            }
        }
    }

    bands.sort_by_key(|b| b.freq_hz);
    for (i, band) in bands.iter_mut().enumerate() {
        band.index = i as u8;
        band.freq_hz = band.freq_hz.clamp(freq_lo, freq_hi);
        band.q = band.q.clamp(AUTOEQ_MIN_Q, AUTOEQ_MAX_Q);
        band.gain_db = band.gain_db.clamp(AUTOEQ_MIN_GAIN_DB, options.max_boost_db);
    }

    // 以最终裁剪后的离散参数重算精确 RMS 与严格 <= 0 dB 防削波余量。
    let mut final_resp = vec![0.0_f64; grid_freqs.len()];
    for band in &bands {
        let coeffs = BiquadCoeffs::from_peq_band(band, options.sample_rate_hz);
        for (f, acc) in grid_freqs.iter().zip(final_resp.iter_mut()) {
            *acc += coeffs.magnitude_db(*f, options.sample_rate_hz);
        }
    }
    let rms_after = rms_diff(&desired, &final_resp);
    let pre_gain = recommended_pre_gain_db(&bands, options.sample_rate_hz)
        .clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);

    Ok(AutoEqSolution {
        bands,
        recommended_pre_gain_db: if pre_gain == 0.0 { 0.0 } else { pre_gain },
        rms_error_before_db: rms_before as f32,
        rms_error_after_db: rms_after as f32,
    })
}

fn validate_autoeq_options(options: &AutoEqOptions) -> Result<(), ProtocolError> {
    if options.band_count == 0 || options.band_count > PEQ_BAND_COUNT_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "options.band_count",
            reason: format!(
                "MM3A 支持 1..={PEQ_BAND_COUNT_MAX} 段 PEQ，请求了 {} 段",
                options.band_count
            ),
        });
    }
    if !options.sample_rate_hz.is_finite() {
        return Err(ProtocolError::NonFiniteValue {
            field: "options.sample_rate_hz",
        });
    }
    if options.sample_rate_hz <= f64::from(PEQ_FREQ_MIN_HZ) * 4.0 {
        return Err(ProtocolError::InvalidParameter {
            field: "options.sample_rate_hz",
            reason: format!("采样率过低：{} Hz", options.sample_rate_hz),
        });
    }
    if !options.max_boost_db.is_finite() {
        return Err(ProtocolError::NonFiniteValue {
            field: "options.max_boost_db",
        });
    }
    if !(0.0..=PEQ_GAIN_MAX_DB).contains(&options.max_boost_db) {
        return Err(ProtocolError::InvalidParameter {
            field: "options.max_boost_db",
            reason: format!(
                "期望范围 [0.0, {PEQ_GAIN_MAX_DB}] dB，实际为 {}",
                options.max_boost_db
            ),
        });
    }
    let min_allowed = f64::from(PEQ_FREQ_MIN_HZ);
    let max_allowed = f64::from(PEQ_FREQ_MAX_HZ);
    if let Some(min_f) = options.min_freq_hz {
        if !min_f.is_finite() {
            return Err(ProtocolError::NonFiniteValue {
                field: "options.min_freq_hz",
            });
        }
        if !(min_allowed..=max_allowed).contains(&min_f) {
            return Err(ProtocolError::InvalidParameter {
                field: "options.min_freq_hz",
                reason: format!(
                    "期望范围 [{PEQ_FREQ_MIN_HZ}, {PEQ_FREQ_MAX_HZ}] Hz，实际为 {min_f}"
                ),
            });
        }
    }
    if let Some(max_f) = options.max_freq_hz {
        if !max_f.is_finite() {
            return Err(ProtocolError::NonFiniteValue {
                field: "options.max_freq_hz",
            });
        }
        if !(min_allowed..=max_allowed).contains(&max_f) {
            return Err(ProtocolError::InvalidParameter {
                field: "options.max_freq_hz",
                reason: format!(
                    "期望范围 [{PEQ_FREQ_MIN_HZ}, {PEQ_FREQ_MAX_HZ}] Hz，实际为 {max_f}"
                ),
            });
        }
    }
    let eff_min = options.min_freq_hz.unwrap_or(min_allowed);
    let eff_max = options.max_freq_hz.unwrap_or(max_allowed);
    if eff_max <= eff_min {
        return Err(ProtocolError::InvalidParameter {
            field: "options.max_freq_hz",
            reason: format!(
                "拟合上限频率必须大于下限频率（min={eff_min:.1} Hz, max={eff_max:.1} Hz）"
            ),
        });
    }
    Ok(())
}

fn sanitize_curve(field: &'static str, points: &[FrPoint]) -> Result<Vec<FrPoint>, ProtocolError> {
    if points.len() < AUTOEQ_MIN_CURVE_POINTS {
        return Err(ProtocolError::InvalidParameter {
            field,
            reason: format!(
                "频响曲线至少需要 {AUTOEQ_MIN_CURVE_POINTS} 个点，实际为 {}",
                points.len()
            ),
        });
    }
    let mut cleaned = Vec::with_capacity(points.len());
    for pt in points {
        if !pt.freq_hz.is_finite() || !pt.spl_db.is_finite() {
            return Err(ProtocolError::NonFiniteValue { field });
        }
        if pt.freq_hz <= 0.0 {
            return Err(ProtocolError::InvalidParameter {
                field,
                reason: format!("频率必须为正值，实际为 {} Hz", pt.freq_hz),
            });
        }
        cleaned.push(FrPoint {
            freq_hz: pt.freq_hz,
            spl_db: pt
                .spl_db
                .clamp(-AUTOEQ_SPL_ABS_LIMIT_DB, AUTOEQ_SPL_ABS_LIMIT_DB),
        });
    }
    cleaned.sort_by(|a, b| a.freq_hz.total_cmp(&b.freq_hz));
    // 合并相同频率点，防止插值分母为零。
    let mut deduped: Vec<FrPoint> = Vec::with_capacity(cleaned.len());
    for pt in cleaned {
        if let Some(last) = deduped.last_mut()
            && (last.freq_hz - pt.freq_hz).abs() <= f64::EPSILON * last.freq_hz.max(1.0)
        {
            last.spl_db = f64::midpoint(last.spl_db, pt.spl_db);
        } else {
            deduped.push(pt);
        }
    }
    if deduped.len() < AUTOEQ_MIN_CURVE_POINTS {
        return Err(ProtocolError::InvalidParameter {
            field,
            reason: "去重后有效频率点不足 2 个".to_owned(),
        });
    }
    Ok(deduped)
}

#[allow(clippy::cast_precision_loss)]
fn build_log_grid(min_f: f64, max_f: f64, count: usize) -> Vec<f64> {
    let ln_min = min_f.ln();
    let ln_max = max_f.ln();
    let denom = (count.saturating_sub(1)).max(1) as f64;
    (0..count)
        .map(|i| (ln_min + (i as f64 / denom) * (ln_max - ln_min)).exp())
        .collect()
}

fn interpolate_log_freq(sorted: &[FrPoint], freq_hz: f64) -> f64 {
    if freq_hz <= sorted[0].freq_hz {
        return sorted[0].spl_db;
    }
    let last = sorted[sorted.len() - 1];
    if freq_hz >= last.freq_hz {
        return last.spl_db;
    }
    let idx = sorted.partition_point(|p| p.freq_hz < freq_hz);
    let p0 = sorted[idx - 1];
    let p1 = sorted[idx];
    let ln0 = p0.freq_hz.ln();
    let ln1 = p1.freq_hz.ln();
    let span = (ln1 - ln0).max(1e-12);
    let t = ((freq_hz.ln() - ln0) / span).clamp(0.0, 1.0);
    p0.spl_db + t * (p1.spl_db - p0.spl_db)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn clamp_freq_hz(freq_hz: f64) -> u16 {
    freq_hz
        .round()
        .clamp(f64::from(PEQ_FREQ_MIN_HZ), f64::from(PEQ_FREQ_MAX_HZ)) as u16
}

fn clamp_freq_hz_in_range(freq_hz: f64, min_hz: u16, max_hz: u16) -> u16 {
    clamp_freq_hz(freq_hz).clamp(min_hz, max_hz)
}

#[allow(clippy::cast_possible_truncation)]
fn estimate_initial_q(
    grid_freqs: &[f64],
    desired: &[f64],
    combined: &[f64],
    peak_idx: usize,
) -> f32 {
    let peak_val = desired[peak_idx] - combined[peak_idx];
    let half_target = peak_val * 0.5;
    let same_sign = |v: f64| (v >= 0.0) == (peak_val >= 0.0) && v.abs() >= half_target.abs();

    let mut left = peak_idx;
    while left > 0 && same_sign(desired[left - 1] - combined[left - 1]) {
        left -= 1;
    }
    let mut right = peak_idx;
    while right + 1 < grid_freqs.len() && same_sign(desired[right + 1] - combined[right + 1]) {
        right += 1;
    }
    let octaves = (grid_freqs[right] / grid_freqs[left]).log2().max(0.15);
    let approx_q = (1.0 / octaves) as f32;
    approx_q.clamp(0.6, 6.0)
}

fn eval_band_response(band: &PeqBand, grid_freqs: &[f64], sample_rate_hz: f64) -> Vec<f64> {
    let coeffs = BiquadCoeffs::from_peq_band(band, sample_rate_hz);
    grid_freqs
        .iter()
        .map(|&f| coeffs.magnitude_db(f, sample_rate_hz))
        .collect()
}

#[allow(clippy::cast_precision_loss)]
fn rms(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mse = values.iter().map(|v| v * v).sum::<f64>() / values.len() as f64;
    mse.sqrt()
}

#[allow(clippy::cast_precision_loss)]
fn rms_diff(desired: &[f64], actual: &[f64]) -> f64 {
    if desired.is_empty() {
        return 0.0;
    }
    let mse = desired
        .iter()
        .zip(actual)
        .map(|(d, a)| {
            let e = d - a;
            e * e
        })
        .sum::<f64>()
        / desired.len() as f64;
    mse.sqrt()
}

fn score_band_with_others(
    band: &PeqBand,
    grid_freqs: &[f64],
    desired: &[f64],
    others: &[f64],
    sample_rate_hz: f64,
) -> (f64, Vec<f64>) {
    let resp = eval_band_response(band, grid_freqs, sample_rate_hz);
    let mut sq_sum = 0.0_f64;
    for ((&d, &o), &r) in desired.iter().zip(others).zip(&resp) {
        let e = d - (o + r);
        sq_sum += e * e;
    }
    (sq_sum, resp)
}

#[allow(clippy::cast_possible_truncation, clippy::too_many_arguments)]
fn optimize_single_band(
    initial: PeqBand,
    grid_freqs: &[f64],
    desired: &[f64],
    others: &[f64],
    sample_rate_hz: f64,
    max_boost_db: f32,
    freq_lo: u16,
    freq_hi: u16,
) -> (PeqBand, Vec<f64>) {
    let mut best = initial;
    let (mut best_err, mut best_resp) =
        score_band_with_others(&best, grid_freqs, desired, others, sample_rate_hz);

    let gain_steps = [2.0_f32, 0.8, 0.3, 0.1];
    let q_factors = [1.45_f32, 1.20, 1.08];
    let freq_factors = [1.14_f64, 1.06, 1.02];

    for round in 0..gain_steps.len() {
        let g_step = gain_steps[round];
        for dir in [-1.0_f32, 1.0_f32] {
            let mut cand = best;
            cand.gain_db = (cand.gain_db + dir * g_step).clamp(AUTOEQ_MIN_GAIN_DB, max_boost_db);
            let (err, resp) =
                score_band_with_others(&cand, grid_freqs, desired, others, sample_rate_hz);
            if err < best_err {
                best = cand;
                best_err = err;
                best_resp = resp;
            }
        }

        if round < q_factors.len() {
            let qf = q_factors[round];
            for factor in [qf, 1.0 / qf] {
                let mut cand = best;
                cand.q = (cand.q * factor).clamp(AUTOEQ_MIN_Q, AUTOEQ_MAX_Q);
                let (err, resp) =
                    score_band_with_others(&cand, grid_freqs, desired, others, sample_rate_hz);
                if err < best_err {
                    best = cand;
                    best_err = err;
                    best_resp = resp;
                }
            }
        }

        if round < freq_factors.len() {
            let ff = freq_factors[round];
            for factor in [ff, 1.0 / ff] {
                let mut cand = best;
                cand.freq_hz =
                    clamp_freq_hz_in_range(f64::from(best.freq_hz) * factor, freq_lo, freq_hi);
                let (err, resp) =
                    score_band_with_others(&cand, grid_freqs, desired, others, sample_rate_hz);
                if err < best_err {
                    best = cand;
                    best_err = err;
                    best_resp = resp;
                }
            }
        }
    }

    (best, best_resp)
}
