//! `RBJ` Audio-EQ-Cookbook 双二阶滤波器频响计算与 8 段峰值余量评估（`recommended_pre_gain_db`）。

use std::f64::consts::PI;

use crate::constants::{PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB};
use crate::types::{FilterType, PeqBand};

/// 单个双二阶滤波器中心频率的奈奎斯特保护比例（防止极点贴近 `fs/2` 失稳）。
const DSP_NYQUIST_GUARD_RATIO: f64 = 0.499;
/// 防削波峰值余量扫频的奈奎斯特上限比例。
const DSP_SWEEP_NYQUIST_RATIO: f64 = 0.495;
/// 增益绝对值低于该阈值（dB）时按旁路处理。
const DSP_BYPASS_GAIN_EPSILON_DB: f32 = 1e-6;
/// 幅频平方下限保护，避免 `log10(0)` 产生 `-Inf`。
const DSP_MAG_SQ_FLOOR: f64 = 1e-24;
/// 推荐 `PRE_GAIN` 防削波余量对数扫频步数。
const DSP_HEADROOM_SWEEP_STEPS: u32 = 256;

/// 归一化后的 `RBJ` Biquad 系数（`a0 = 1.0`）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiquadCoeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl BiquadCoeffs {
    pub const BYPASS: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// 计算单个 `PeqBand` 对应的 `RBJ` Audio-EQ-Cookbook 系数。
    pub fn from_peq_band(band: &PeqBand, sample_rate_hz: f64) -> Self {
        if band.filter_type == FilterType::Off
            || !sample_rate_hz.is_finite()
            || sample_rate_hz <= 0.0
            || !band.q.is_finite()
            || !band.gain_db.is_finite()
            || band.q <= 0.0
        {
            return Self::BYPASS;
        }
        let f0 = f64::from(band.freq_hz);
        if f0 <= 0.0 || f0 >= sample_rate_hz * DSP_NYQUIST_GUARD_RATIO {
            return Self::BYPASS;
        }
        if matches!(
            band.filter_type,
            FilterType::Peaking | FilterType::LowShelf | FilterType::HighShelf
        ) && band.gain_db.abs() < DSP_BYPASS_GAIN_EPSILON_DB
        {
            return Self::BYPASS;
        }

        let w0 = 2.0 * PI * f0 / sample_rate_hz;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let q = f64::from(band.q);
        let alpha = sin_w0 / (2.0 * q);
        let a = 10.0_f64.powf(f64::from(band.gain_db) / 40.0);
        if !a.is_finite() || a <= 0.0 {
            return Self::BYPASS;
        }

        let (b0, b1, b2, a0, a1, a2) = match band.filter_type {
            FilterType::Off => return Self::BYPASS,
            FilterType::Peaking => (
                1.0 + alpha * a,
                -2.0 * cos_w0,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos_w0,
                1.0 - alpha / a,
            ),
            FilterType::LowShelf => {
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
                    a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
                    (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            FilterType::HighShelf => {
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
                    a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
                    (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            FilterType::LowPass => (
                (1.0 - cos_w0) * 0.5,
                1.0 - cos_w0,
                (1.0 - cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            FilterType::HighPass => (
                f64::midpoint(1.0, cos_w0),
                -(1.0 + cos_w0),
                f64::midpoint(1.0, cos_w0),
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
        };

        if !a0.is_finite() || a0.abs() <= 1e-18 {
            return Self::BYPASS;
        }
        let coeffs = Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        };
        if coeffs.b0.is_finite()
            && coeffs.b1.is_finite()
            && coeffs.b2.is_finite()
            && coeffs.a1.is_finite()
            && coeffs.a2.is_finite()
        {
            coeffs
        } else {
            Self::BYPASS
        }
    }

    /// 计算滤波器在 `freq_hz` 处的幅频响应（dB）。
    pub fn magnitude_db(&self, freq_hz: f64, sample_rate_hz: f64) -> f64 {
        if !freq_hz.is_finite() || !sample_rate_hz.is_finite() || sample_rate_hz <= 0.0 {
            return 0.0;
        }
        let w = 2.0 * PI * freq_hz / sample_rate_hz;
        let cos_w = w.cos();
        let sin_w = w.sin();
        let cos_double = (2.0 * w).cos();
        let sin_double = (2.0 * w).sin();

        let num_re = self.b0 + self.b1 * cos_w + self.b2 * cos_double;
        let num_im = -self.b1 * sin_w - self.b2 * sin_double;
        let den_re = 1.0 + self.a1 * cos_w + self.a2 * cos_double;
        let den_im = -self.a1 * sin_w - self.a2 * sin_double;

        let num_mag_sq = num_re.mul_add(num_re, num_im * num_im);
        let den_mag_sq = den_re.mul_add(den_re, den_im * den_im);
        let mag_sq = (num_mag_sq / den_mag_sq.max(DSP_MAG_SQ_FLOOR)).max(DSP_MAG_SQ_FLOOR);
        10.0 * mag_sq.log10()
    }
}

/// 计算全部 `bands` 级联后在 `freq_hz` 处的总幅频响应（dB）。
pub fn cascade_magnitude_db(bands: &[PeqBand], freq_hz: f64, sample_rate_hz: f64) -> f64 {
    if !freq_hz.is_finite() || !sample_rate_hz.is_finite() || sample_rate_hz <= 0.0 {
        return 0.0;
    }
    bands
        .iter()
        .map(|b| {
            BiquadCoeffs::from_peq_band(b, sample_rate_hz).magnitude_db(freq_hz, sample_rate_hz)
        })
        .sum()
}

/// 扫频 `20 Hz..=20 kHz` 的 256 个对数采样点及各激活频段的精确中心频率，
/// 计算推荐的防削波 `PRE_GAIN` 余量（dB，严格 `<= 0.0 dB`）。
#[allow(clippy::cast_possible_truncation)]
pub fn recommended_pre_gain_db(bands: &[PeqBand], sample_rate_hz: f64) -> f32 {
    if bands.is_empty() || !sample_rate_hz.is_finite() || sample_rate_hz <= 0.0 {
        return 0.0;
    }
    let coeffs: Vec<BiquadCoeffs> = bands
        .iter()
        .map(|b| BiquadCoeffs::from_peq_band(b, sample_rate_hz))
        .collect();

    let sweep_min_hz = f64::from(PEQ_FREQ_MIN_HZ);
    let sweep_max_hz = f64::from(PEQ_FREQ_MAX_HZ);
    let nyquist_cap = (sample_rate_hz * DSP_SWEEP_NYQUIST_RATIO).min(sweep_max_hz);
    if nyquist_cap < sweep_min_hz {
        return 0.0;
    }
    let log_min = sweep_min_hz.ln();
    let log_max = nyquist_cap.ln();
    let mut peak_boost_db = 0.0_f64;

    for i in 0..=DSP_HEADROOM_SWEEP_STEPS {
        let frac = f64::from(i) / f64::from(DSP_HEADROOM_SWEEP_STEPS);
        let freq = (log_min + frac * (log_max - log_min)).exp();
        let total_db: f64 = coeffs
            .iter()
            .map(|c| c.magnitude_db(freq, sample_rate_hz))
            .sum();
        if total_db > peak_boost_db {
            peak_boost_db = total_db;
        }
    }

    for band in bands {
        if band.filter_type != FilterType::Off {
            let freq = f64::from(band.freq_hz).clamp(sweep_min_hz, nyquist_cap);
            let total_db: f64 = coeffs
                .iter()
                .map(|c| c.magnitude_db(freq, sample_rate_hz))
                .sum();
            if total_db > peak_boost_db {
                peak_boost_db = total_db;
            }
        }
    }

    if peak_boost_db <= 0.0 {
        0.0
    } else {
        ((-peak_boost_db) as f32).clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB)
    }
}
