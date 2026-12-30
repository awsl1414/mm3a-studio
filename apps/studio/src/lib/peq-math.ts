/**
 * RBJ Audio-EQ-Cookbook 双二阶滤波器幅频响应计算（与 `crates/mm3a-protocol/src/dsp.rs` 公式保持一致）。
 */

import { AUDIO_DEFAULTS, clampPreGainDb, PEQ_LIMITS } from './constants';
import type { FilterType, FrPointDto, PeqBand } from './types';

export type PeqBandLike = PeqBand & { enabled?: boolean };

const RBJ_NYQUIST_GUARD_RATIO = 0.499;
const RBJ_SCAN_NYQUIST_RATIO = 0.495;
const RBJ_ZERO_GAIN_EPSILON = 1e-6;
const RBJ_GAIN_DB_DIVISOR = 40;
const RBJ_MAG_SQ_FLOOR = 1e-24;
const RBJ_DECIBEL_POWER_SCALE = 10;
const RBJ_SCAN_STEPS = 256;
const RBJ_HEADROOM_ROUND_SCALE = 10;
const WORKBENCH_DEFAULT_SAMPLE_COUNT = 240;
const SPARKLINE_DEFAULT_SAMPLE_COUNT = 48;

const APO_FILTER_CODE_MAP: Readonly<Record<FilterType, string>> = {
  Peaking: 'PK',
  LowShelf: 'LS',
  HighShelf: 'HS',
  LowPass: 'LP',
  HighPass: 'HP',
  Off: 'PK',
};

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

export function computeBiquadCoeffs(band: PeqBandLike, sampleRateHz: number): BiquadCoeffs {
  if (
    band.enabled === false ||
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
  bands: readonly PeqBandLike[],
  freqHz: number,
  sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
): number {
  if (!Number.isFinite(freqHz) || !Number.isFinite(sampleRateHz) || sampleRateHz <= 0) {
    return 0;
  }
  let total = 0;
  for (const band of bands) {
    if (band.enabled === false) continue;
    const coeffs = computeBiquadCoeffs(band, sampleRateHz);
    total += biquadMagnitudeDb(coeffs, freqHz, sampleRateHz);
  }
  return total;
}

export function recommendedPreGainDb(
  bands: readonly PeqBandLike[],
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
    if (band.enabled !== false && band.filter_type !== 'Off') {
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

function ensureSortedFrPoints(points: readonly FrPointDto[]): readonly FrPointDto[] {
  if (points.length <= 1) return points;
  for (let i = 1; i < points.length; i++) {
    if (points[i].freqHz < points[i - 1].freqHz) {
      return [...points].sort((a, b) => a.freqHz - b.freqHz);
    }
  }
  return points;
}

/** 对数频率轴线性插值，计算任意频点上的 SPL 响应（dB）。 */
export function interpolateFrCurveDb(points: readonly FrPointDto[], freqHz: number): number {
  if (points.length === 0 || !Number.isFinite(freqHz) || freqHz <= 0) {
    return 0;
  }
  const sorted = ensureSortedFrPoints(points);
  if (sorted.length === 1 || freqHz <= sorted[0].freqHz) {
    return sorted[0].splDb;
  }
  const last = sorted[sorted.length - 1];
  if (freqHz >= last.freqHz) {
    return last.splDb;
  }

  let lo = 0;
  let hi = sorted.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (sorted[mid].freqHz <= freqHz) {
      lo = mid;
    } else {
      hi = mid;
    }
  }
  const a = sorted[lo];
  const b = sorted[hi];
  const span = Math.log(b.freqHz) - Math.log(a.freqHz);
  if (span <= 0) return a.splDb;
  const t = (Math.log(freqHz) - Math.log(a.freqHz)) / span;
  return a.splDb + (b.splDb - a.splDb) * t;
}

export interface EvaluateWorkbenchCurvesOptions {
  bands: readonly PeqBandLike[];
  originalFrPoints: readonly FrPointDto[];
  targetPoints?: readonly FrPointDto[] | null;
  stashBands?: readonly PeqBandLike[] | null;
  selectedBandIndex?: number | null;
  sampleRateHz?: number;
  sampleCount?: number;
  normalizeMode: 'absolute' | 'relative';
  normalizeDb: number;
  normalizeHz: number;
}

export interface EvaluatedWorkbenchCurves {
  freqsHz: number[];
  peqDb: number[];
  originalDb: number[];
  equalizedDb: number[];
  targetDb?: number[];
  stashEqualizedDb?: number[];
  selectedBandDb?: number[];
}

/**
 * 一次性求值调音工作台全部曲线（PEQ 响应、原始频响、均衡后频响、目标曲线、暂存对比与选中段响应）。
 * - `absolute` 模式以 `normalizeDb @ normalizeHz` 对齐（对齐官方 `60 dB @ 500 Hz` 视图）；
 * - `relative` 模式以 `0 dB` 为中心展示纯均衡响应。
 */
export function evaluateWorkbenchCurves(
  options: EvaluateWorkbenchCurvesOptions,
): EvaluatedWorkbenchCurves {
  const sampleRateHz =
    options.sampleRateHz !== undefined &&
    Number.isFinite(options.sampleRateHz) &&
    options.sampleRateHz > 0
      ? options.sampleRateHz
      : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ;
  const sampleCount = Math.max(
    16,
    Math.floor(options.sampleCount ?? WORKBENCH_DEFAULT_SAMPLE_COUNT),
  );
  const normHz = Math.max(
    PEQ_LIMITS.FREQ_MIN,
    Math.min(PEQ_LIMITS.FREQ_MAX, Number.isFinite(options.normalizeHz) ? options.normalizeHz : 500),
  );
  const normDb = Number.isFinite(options.normalizeDb) ? options.normalizeDb : 60;
  const isAbsolute = options.normalizeMode === 'absolute';

  const sortedOrig = ensureSortedFrPoints(options.originalFrPoints);
  const hasOriginal = sortedOrig.length > 0;
  const origAnchor = hasOriginal ? interpolateFrCurveDb(sortedOrig, normHz) : 0;
  const origOffset = isAbsolute ? normDb - origAnchor : -origAnchor;

  const sortedTarget =
    options.targetPoints && options.targetPoints.length > 0
      ? ensureSortedFrPoints(options.targetPoints)
      : null;
  const targetAnchor = sortedTarget ? interpolateFrCurveDb(sortedTarget, normHz) : 0;
  const targetOffset = isAbsolute ? normDb - targetAnchor : -targetAnchor;

  const bandCoeffs = options.bands.map((band) => computeBiquadCoeffs(band, sampleRateHz));
  const stashCoeffs =
    options.stashBands && options.stashBands.length > 0
      ? options.stashBands.map((band) => computeBiquadCoeffs(band, sampleRateHz))
      : null;
  const selectedIdx =
    options.selectedBandIndex !== undefined &&
    options.selectedBandIndex !== null &&
    options.selectedBandIndex >= 0 &&
    options.selectedBandIndex < bandCoeffs.length
      ? options.selectedBandIndex
      : null;
  const selectedCoeffs = selectedIdx !== null ? bandCoeffs[selectedIdx] : null;

  const logMin = Math.log(PEQ_LIMITS.FREQ_MIN);
  const logMax = Math.log(PEQ_LIMITS.FREQ_MAX);

  const freqsHz: number[] = new Array(sampleCount);
  const peqDb: number[] = new Array(sampleCount);
  const originalDb: number[] = new Array(sampleCount);
  const equalizedDb: number[] = new Array(sampleCount);
  const targetDb = sortedTarget ? new Array<number>(sampleCount) : undefined;
  const stashEqualizedDb = stashCoeffs ? new Array<number>(sampleCount) : undefined;
  const selectedBandDb = selectedCoeffs ? new Array<number>(sampleCount) : undefined;

  for (let i = 0; i < sampleCount; i++) {
    const t = sampleCount > 1 ? i / (sampleCount - 1) : 0;
    const freq = Math.exp(logMin + t * (logMax - logMin));
    freqsHz[i] = freq;

    let peq = 0;
    for (const c of bandCoeffs) {
      peq += biquadMagnitudeDb(c, freq, sampleRateHz);
    }
    peqDb[i] = peq;

    const orig = hasOriginal
      ? interpolateFrCurveDb(sortedOrig, freq) + origOffset
      : isAbsolute
        ? normDb
        : 0;
    originalDb[i] = orig;
    equalizedDb[i] = isAbsolute ? orig + peq : peq;

    if (sortedTarget && targetDb) {
      targetDb[i] = interpolateFrCurveDb(sortedTarget, freq) + targetOffset;
    }

    if (stashCoeffs && stashEqualizedDb) {
      let stashPeq = 0;
      for (const c of stashCoeffs) {
        stashPeq += biquadMagnitudeDb(c, freq, sampleRateHz);
      }
      stashEqualizedDb[i] = isAbsolute ? orig + stashPeq : stashPeq;
    }

    if (selectedCoeffs && selectedBandDb) {
      selectedBandDb[i] = biquadMagnitudeDb(selectedCoeffs, freq, sampleRateHz);
    }
  }

  return {
    freqsHz,
    peqDb,
    originalDb,
    equalizedDb,
    ...(targetDb ? { targetDb } : {}),
    ...(stashEqualizedDb ? { stashEqualizedDb } : {}),
    ...(selectedBandDb ? { selectedBandDb } : {}),
  };
}

export interface MiniSparklineSample {
  points: Array<{ x: number; y: number }>;
  minDb: number;
  maxDb: number;
}

/** 高效采样迷你曲线（供社区调音卡片渲染，x ∈ [0, 1] 对应 20 Hz..20 kHz 对数轴，y 为 dB 响应）。 */
export function sampleMiniSparkline(
  bands: readonly PeqBandLike[],
  sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
  sampleCount: number = SPARKLINE_DEFAULT_SAMPLE_COUNT,
): MiniSparklineSample {
  const count = Math.max(8, Math.floor(sampleCount));
  const rate =
    Number.isFinite(sampleRateHz) && sampleRateHz > 0
      ? sampleRateHz
      : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ;
  const coeffsList = bands.map((band) => computeBiquadCoeffs(band, rate));
  const logMin = Math.log(PEQ_LIMITS.FREQ_MIN);
  const logMax = Math.log(PEQ_LIMITS.FREQ_MAX);

  const points: Array<{ x: number; y: number }> = new Array(count);
  let minDb = Number.POSITIVE_INFINITY;
  let maxDb = Number.NEGATIVE_INFINITY;

  for (let i = 0; i < count; i++) {
    const x = count > 1 ? i / (count - 1) : 0;
    const freq = Math.exp(logMin + x * (logMax - logMin));
    let y = 0;
    for (const c of coeffsList) {
      y += biquadMagnitudeDb(c, freq, rate);
    }
    points[i] = { x, y };
    if (y < minDb) minDb = y;
    if (y > maxDb) maxDb = y;
  }

  return {
    points,
    minDb: Number.isFinite(minDb) ? minDb : 0,
    maxDb: Number.isFinite(maxDb) ? maxDb : 0,
  };
}

/** 解析 `.csv` / `.txt` / `.frd` 频响测量文本为升序去重的合法 `FrPointDto[]`。 */
export function parseFrequencyResponseText(text: string): FrPointDto[] {
  const rawPoints: FrPointDto[] = [];
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#') || line.startsWith('*') || line.startsWith('//')) {
      continue;
    }
    const tokens = line.split(/[,\t;\s]+/).filter(Boolean);
    if (tokens.length < 2) continue;
    const freqHz = Number(tokens[0]);
    const splDb = Number(tokens[1]);
    if (
      Number.isFinite(freqHz) &&
      Number.isFinite(splDb) &&
      freqHz >= PEQ_LIMITS.FREQ_MIN &&
      freqHz <= PEQ_LIMITS.FREQ_MAX &&
      splDb >= -200 &&
      splDb <= 200
    ) {
      rawPoints.push({ freqHz, splDb });
    }
  }

  if (rawPoints.length === 0) return [];
  rawPoints.sort((a, b) => a.freqHz - b.freqHz);

  // 对重合频点求均值去重，确保对数插值分母严格大于 0。
  const deduped: FrPointDto[] = [];
  let sumSpl = rawPoints[0].splDb;
  let count = 1;
  let currentFreq = rawPoints[0].freqHz;

  for (let i = 1; i < rawPoints.length; i++) {
    const pt = rawPoints[i];
    if (Math.abs(pt.freqHz - currentFreq) <= 1e-6) {
      sumSpl += pt.splDb;
      count += 1;
    } else {
      deduped.push({ freqHz: currentFreq, splDb: sumSpl / count });
      currentFreq = pt.freqHz;
      sumSpl = pt.splDb;
      count = 1;
    }
  }
  deduped.push({ freqHz: currentFreq, splDb: sumSpl / count });
  return deduped;
}

/** 导出任意 N 段工作台滤波器为 Equalizer APO / REW 文本（旁路/禁用段自动注释，Preamp 严格 <= 0 dB）。 */
export function serializeBandsToApoText(bands: readonly PeqBandLike[], preGainDb: number): string {
  const safePreGain = clampPreGainDb(preGainDb);
  const lines: string[] = [`Preamp: ${safePreGain.toFixed(1)} dB`];
  let activeSeq = 0;

  for (let idx = 0; idx < bands.length; idx++) {
    const band = bands[idx];
    const code = APO_FILTER_CODE_MAP[band.filter_type] ?? 'PK';
    const freq = Math.round(
      Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, band.freq_hz)),
    );
    const gain = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, band.gain_db));
    const q = Math.max(PEQ_LIMITS.Q_MIN, Math.min(PEQ_LIMITS.Q_MAX, band.q));
    const isActive = band.enabled !== false && band.filter_type !== 'Off';

    if (isActive) {
      activeSeq += 1;
      lines.push(
        `Filter ${activeSeq}: ON ${code} Fc ${freq} Hz Gain ${gain.toFixed(1)} dB Q ${q.toFixed(2)}`,
      );
    } else {
      lines.push(
        `# Bypassed Band ${idx + 1}: OFF ${code} Fc ${freq} Hz Gain ${gain.toFixed(1)} dB Q ${q.toFixed(2)}`,
      );
    }
  }

  return lines.join('\n');
}
