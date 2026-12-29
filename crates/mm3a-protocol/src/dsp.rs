//! RBJ Audio-EQ-Cookbook biquad frequency response evaluator and
//! 8-band peak headroom calculator (`recommended_pre_gain_db`).

use std::f64::consts::PI;

use crate::constants::{PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB};
use crate::types::{FilterType, PeqBand};

/// Normalized RBJ biquad coefficients (`a0 = 1.0`).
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

    /// Computes RBJ Audio-EQ-Cookbook coefficients for a single `PeqBand`.
    pub fn from_peq_band(band: &PeqBand, sample_rate_hz: f64) -> Self {
        if band.filter_type == FilterType::Off
            || sample_rate_hz <= 0.0
            || !band.q.is_finite()
            || !band.gain_db.is_finite()
            || band.q <= 0.0
        {
            return Self::BYPASS;
        }
        let f0 = f64::from(band.freq_hz);
        if f0 <= 0.0 || f0 >= sample_rate_hz * 0.499 {
            return Self::BYPASS;
        }
        if matches!(
            band.filter_type,
            FilterType::Peaking | FilterType::LowShelf | FilterType::HighShelf
        ) && band.gain_db.abs() < 1e-6
        {
            return Self::BYPASS;
        }

        let w0 = 2.0 * PI * f0 / sample_rate_hz;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let q = f64::from(band.q);
        let alpha = sin_w0 / (2.0 * q);
        let a = 10.0_f64.powf(f64::from(band.gain_db) / 40.0);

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

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    /// Evaluates the magnitude response in dB at `freq_hz`.
    pub fn magnitude_db(&self, freq_hz: f64, sample_rate_hz: f64) -> f64 {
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
        let mag_sq = (num_mag_sq / den_mag_sq.max(1e-24)).max(1e-24);
        10.0 * mag_sq.log10()
    }
}

/// Evaluates the combined cascade magnitude response (in dB) of all `bands` at `freq_hz`.
pub fn cascade_magnitude_db(bands: &[PeqBand], freq_hz: f64, sample_rate_hz: f64) -> f64 {
    bands
        .iter()
        .map(|b| {
            BiquadCoeffs::from_peq_band(b, sample_rate_hz).magnitude_db(freq_hz, sample_rate_hz)
        })
        .sum()
}

/// Computes the recommended anti-clipping `PRE_GAIN` headroom (in dB, strictly `<= 0.0 dB`)
/// by sweeping 256 log-spaced frequencies across `20 Hz..=20 kHz` plus every active band's
/// exact center frequency.
#[allow(clippy::cast_possible_truncation)]
pub fn recommended_pre_gain_db(bands: &[PeqBand], sample_rate_hz: f64) -> f32 {
    if bands.is_empty() || sample_rate_hz <= 0.0 {
        return 0.0;
    }
    let coeffs: Vec<BiquadCoeffs> = bands
        .iter()
        .map(|b| BiquadCoeffs::from_peq_band(b, sample_rate_hz))
        .collect();

    let nyquist_cap = (sample_rate_hz * 0.495).min(20_000.0);
    let log_min = 20.0_f64.ln();
    let log_max = nyquist_cap.max(20.0).ln();
    let mut peak_boost_db = 0.0_f64;

    let steps = 256_u32;
    for i in 0..=steps {
        let frac = f64::from(i) / f64::from(steps);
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
            let freq = f64::from(band.freq_hz).clamp(20.0, nyquist_cap);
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
