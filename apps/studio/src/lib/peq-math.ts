/**
 * RBJ Audio-EQ-Cookbook 双二阶滤波器幅频响应计算（与 `crates/mm3a-protocol/src/dsp.rs` 公式保持一致）。
 */

import { AUDIO_DEFAULTS, PEQ_LIMITS } from './constants';
import type { PeqBand } from './types';

const RBJ_NYQUIST_GUARD_RATIO = 0.499;
const RBJ_SCAN_NYQUIST_RATIO = 0.495;
const RBJ_ZERO_GAIN_EPSILON = 1e-6;
const RBJ_GAIN_DB_DIVISOR = 40;
const RBJ_MAG_SQ_FLOOR = 1e-24;
const RBJ_DECIBEL_POWER_SCALE = 10;
const RBJ_SCAN_STEPS = 256;
const RBJ_HEADROOM_ROUND_SCALE = 10;

export interface BiquadCoeffs {
  b0: number;
  b1: number;
  b2: number;
  a1: number;
  a2: number;
}

export const BYPASS_COEFFS: Readonly<BiquadCoeffs> = {
  b0: 1,
  b1: 0,
  b2: 0,
  a1: 0,
  a2: 0,
};

export function computeBiquadCoeffs(band: PeqBand, sampleRateHz: number): BiquadCoeffs {
  if (
    band.filter_type === 'Off' ||
    !Number.isFinite(sampleRateHz) ||
    sampleRateHz <= 0 ||
    !Number.isFinite(band.q) ||
    !Number.isFinite(band.gain_db) ||
    band.q <= 0
  ) {
    return BYPASS_COEFFS;
  }

  const f0 = band.freq_hz;
  if (f0 <= 0 || f0 >= sampleRateHz * RBJ_NYQUIST_GUARD_RATIO) {
    return BYPASS_COEFFS;
  }

  if (
    (band.filter_type === 'Peaking' ||
      band.filter_type === 'LowShelf' ||
      band.filter_type === 'HighShelf') &&
    Math.abs(band.gain_db) < RBJ_ZERO_GAIN_EPSILON
  ) {
    return BYPASS_COEFFS;
  }

  const w0 = (2 * Math.PI * f0) / sampleRateHz;
  const cosW0 = Math.cos(w0);
  const sinW0 = Math.sin(w0);
  const alpha = sinW0 / (2 * band.q);
  const a = 10 ** (band.gain_db / RBJ_GAIN_DB_DIVISOR);

  let b0 = 1;
  let b1 = 0;
  let b2 = 0;
  let a0 = 1;
  let a1 = 0;
  let a2 = 0;

  switch (band.filter_type) {
    case 'Peaking':
      b0 = 1 + alpha * a;
      b1 = -2 * cosW0;
      b2 = 1 - alpha * a;
      a0 = 1 + alpha / a;
      a1 = -2 * cosW0;
      a2 = 1 - alpha / a;
      break;
    case 'LowShelf': {
      const twoSqrtAAlpha = 2 * Math.sqrt(a) * alpha;
      b0 = a * (a + 1 - (a - 1) * cosW0 + twoSqrtAAlpha);
      b1 = 2 * a * (a - 1 - (a + 1) * cosW0);
      b2 = a * (a + 1 - (a - 1) * cosW0 - twoSqrtAAlpha);
      a0 = a + 1 + (a - 1) * cosW0 + twoSqrtAAlpha;
      a1 = -2 * (a - 1 + (a + 1) * cosW0);
      a2 = a + 1 + (a - 1) * cosW0 - twoSqrtAAlpha;
      break;
    }
    case 'HighShelf': {
      const twoSqrtAAlpha = 2 * Math.sqrt(a) * alpha;
      b0 = a * (a + 1 + (a - 1) * cosW0 + twoSqrtAAlpha);
      b1 = -2 * a * (a - 1 + (a + 1) * cosW0);
      b2 = a * (a + 1 + (a - 1) * cosW0 - twoSqrtAAlpha);
      a0 = a + 1 - (a - 1) * cosW0 + twoSqrtAAlpha;
      a1 = 2 * (a - 1 - (a + 1) * cosW0);
      a2 = a + 1 - (a - 1) * cosW0 - twoSqrtAAlpha;
      break;
    }
    case 'LowPass':
      b0 = (1 - cosW0) * 0.5;
      b1 = 1 - cosW0;
      b2 = (1 - cosW0) * 0.5;
      a0 = 1 + alpha;
      a1 = -2 * cosW0;
      a2 = 1 - alpha;
      break;
    case 'HighPass':
      b0 = (1 + cosW0) * 0.5;
      b1 = -(1 + cosW0);
      b2 = (1 + cosW0) * 0.5;
      a0 = 1 + alpha;
      a1 = -2 * cosW0;
      a2 = 1 - alpha;
      break;
    default:
      return BYPASS_COEFFS;
  }

  return {
    b0: b0 / a0,
    b1: b1 / a0,
    b2: b2 / a0,
    a1: a1 / a0,
    a2: a2 / a0,
  };
}

export function biquadMagnitudeDb(
  coeffs: BiquadCoeffs,
  freqHz: number,
  sampleRateHz: number,
): number {
  if (!Number.isFinite(freqHz) || !Number.isFinite(sampleRateHz) || sampleRateHz <= 0) {
    return 0;
  }
  const w = (2 * Math.PI * freqHz) / sampleRateHz;
  const cosW = Math.cos(w);
  const sinW = Math.sin(w);
  const cos2W = Math.cos(2 * w);
  const sin2W = Math.sin(2 * w);

  const numRe = coeffs.b0 + coeffs.b1 * cosW + coeffs.b2 * cos2W;
  const numIm = -coeffs.b1 * sinW - coeffs.b2 * sin2W;
  const denRe = 1 + coeffs.a1 * cosW + coeffs.a2 * cos2W;
  const denIm = -coeffs.a1 * sinW - coeffs.a2 * sin2W;

  const numMagSq = numRe * numRe + numIm * numIm;
  const denMagSq = Math.max(RBJ_MAG_SQ_FLOOR, denRe * denRe + denIm * denIm);
  return RBJ_DECIBEL_POWER_SCALE * Math.log10(Math.max(RBJ_MAG_SQ_FLOOR, numMagSq / denMagSq));
}

export function cascadeMagnitudeDb(
  bands: readonly PeqBand[],
  freqHz: number,
  sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
): number {
  if (!Number.isFinite(freqHz) || !Number.isFinite(sampleRateHz) || sampleRateHz <= 0) {
    return 0;
  }
  let total = 0;
  for (const band of bands) {
    const coeffs = computeBiquadCoeffs(band, sampleRateHz);
    total += biquadMagnitudeDb(coeffs, freqHz, sampleRateHz);
  }
  return total;
}

export function recommendedPreGainDb(
  bands: readonly PeqBand[],
  sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
): number {
  if (bands.length === 0 || !Number.isFinite(sampleRateHz) || sampleRateHz <= 0) {
    return 0;
  }
  const coeffsList = bands.map((band) => computeBiquadCoeffs(band, sampleRateHz));
  const nyquistCap = Math.min(sampleRateHz * RBJ_SCAN_NYQUIST_RATIO, PEQ_LIMITS.FREQ_MAX);
  const logMin = Math.log(PEQ_LIMITS.FREQ_MIN);
  const logMax = Math.log(Math.max(PEQ_LIMITS.FREQ_MIN, nyquistCap));
  let peakBoostDb = 0;

  for (let i = 0; i <= RBJ_SCAN_STEPS; i++) {
    const freq = Math.exp(logMin + (i / RBJ_SCAN_STEPS) * (logMax - logMin));
    let total = 0;
    for (const c of coeffsList) {
      total += biquadMagnitudeDb(c, freq, sampleRateHz);
    }
    if (total > peakBoostDb) peakBoostDb = total;
  }

  for (const band of bands) {
    if (band.filter_type !== 'Off') {
      const freq = Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(nyquistCap, band.freq_hz));
      let total = 0;
      for (const c of coeffsList) {
        total += biquadMagnitudeDb(c, freq, sampleRateHz);
      }
      if (total > peakBoostDb) peakBoostDb = total;
    }
  }

  if (peakBoostDb <= 0) return 0;
  const clamped = Math.max(
    PEQ_LIMITS.PRE_GAIN_MIN,
    Math.min(PEQ_LIMITS.PRE_GAIN_MAX, -peakBoostDb),
  );
  return Math.round(clamped * RBJ_HEADROOM_ROUND_SCALE) / RBJ_HEADROOM_ROUND_SCALE;
}
