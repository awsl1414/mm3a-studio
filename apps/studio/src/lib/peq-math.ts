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
const RBJ_SUB_BASS_SCAN_STEPS = 64;
const RBJ_SUB_BASS_MIN_HZ = 20;
const RBJ_SUB_BASS_MAX_HZ = 80;
const RBJ_HEADROOM_ROUND_SCALE = 10;
const RBJ_HEADROOM_CEIL_EPSILON = 1e-6;
export const HEADROOM_CLIPPING_THRESHOLD_DB = 0.05;
const WORKBENCH_DEFAULT_SAMPLE_COUNT = 240;
const SPARKLINE_DEFAULT_SAMPLE_COUNT = 48;
const SPARKLINE_CACHE_MAX_ENTRIES = 256;
const TRIG_LUT_CACHE_MAX_ENTRIES = 32;

/** 预计算对数频率网格的三角函数查表，消除高频重绘时的重复 Math.cos/Math.sin 调用。 */
export interface LogFreqTrigLut {
  readonly minFreqHz: number;
  readonly maxFreqHz: number;
  readonly sampleCount: number;
  readonly sampleRateHz: number;
  readonly freqsHz: Float64Array;
  readonly cosW: Float64Array;
  readonly sinW: Float64Array;
  readonly cos2W: Float64Array;
  readonly sin2W: Float64Array;
}

const trigLutCache = new Map<string, LogFreqTrigLut>();
const miniSparklineCache = new Map<string, MiniSparklineSample>();

/** 获取或构建对数等距频率网格三角查表（按参数签名有界 LRU 缓存）。 */
export function getLogFreqTrigLut(
  minFreqHz: number,
  maxFreqHz: number,
  sampleCount: number,
  sampleRateHz: number,
): LogFreqTrigLut {
  const safeCount = Math.max(2, Math.floor(sampleCount));
  const safeRate =
    Number.isFinite(sampleRateHz) && sampleRateHz > 0
      ? sampleRateHz
      : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ;
  const safeMin = Math.max(1, minFreqHz);
  const safeMax = Math.max(safeMin, maxFreqHz);
  const key = `${safeMin}:${safeMax}:${safeCount}:${safeRate}`;

  const cached = trigLutCache.get(key);
  if (cached) {
    trigLutCache.delete(key);
    trigLutCache.set(key, cached);
    return cached;
  }

  const freqsHz = new Float64Array(safeCount);
  const cosW = new Float64Array(safeCount);
  const sinW = new Float64Array(safeCount);
  const cos2W = new Float64Array(safeCount);
  const sin2W = new Float64Array(safeCount);

  const logMin = Math.log(safeMin);
  const logSpan = Math.log(safeMax) - logMin;
  const twoPiOverFs = (2 * Math.PI) / safeRate;
  const denom = safeCount - 1;

  for (let i = 0; i < safeCount; i++) {
    const freq = Math.exp(logMin + (i / denom) * logSpan);
    freqsHz[i] = freq;
    const w = twoPiOverFs * freq;
    cosW[i] = Math.cos(w);
    sinW[i] = Math.sin(w);
    cos2W[i] = Math.cos(2 * w);
    sin2W[i] = Math.sin(2 * w);
  }

  const lut: LogFreqTrigLut = {
    minFreqHz: safeMin,
    maxFreqHz: safeMax,
    sampleCount: safeCount,
    sampleRateHz: safeRate,
    freqsHz,
    cosW,
    sinW,
    cos2W,
    sin2W,
  };

  if (trigLutCache.size >= TRIG_LUT_CACHE_MAX_ENTRIES) {
    const oldestKey = trigLutCache.keys().next().value;
    if (oldestKey !== undefined) {
      trigLutCache.delete(oldestKey);
    }
  }
  trigLutCache.set(key, lut);
  return lut;
}

function buildBandSignature(band: PeqBandLike): string {
  return band.enabled === false || band.filter_type === 'Off'
    ? '0'
    : `${band.filter_type}:${band.freq_hz}:${band.q}:${band.gain_db}`;
}

function buildMiniSparklineCacheKey(
  bands: readonly PeqBandLike[],
  sampleRateHz: number,
  sampleCount: number,
): string {
  const parts = new Array<string>(bands.length + 2);
  parts[0] = String(sampleRateHz);
  parts[1] = String(sampleCount);
  for (let i = 0; i < bands.length; i++) {
    parts[i + 2] = buildBandSignature(bands[i]);
  }
  return parts.join('|');
}

const VALID_FILTER_TYPES = new Set<FilterType>([
  'Off',
  'LowShelf',
  'Peaking',
  'HighShelf',
  'LowPass',
  'HighPass',
]);

const APO_FILTER_CODE_MAP: Readonly<Record<FilterType, string>> = {
  Peaking: 'PK',
  LowShelf: 'LS',
  HighShelf: 'HS',
  LowPass: 'LPQ',
  HighPass: 'HPQ',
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
    !Number.isFinite(band.freq_hz) ||
    !Number.isFinite(band.q) ||
    !Number.isFinite(band.gain_db) ||
    band.q <= 0 ||
    band.freq_hz <= 0 ||
    band.freq_hz >= sampleRateHz * RBJ_NYQUIST_GUARD_RATIO
  ) {
    return BYPASS_COEFFS;
  }

  const f0 = band.freq_hz;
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
  if (!Number.isFinite(a) || a <= 0) return BYPASS_COEFFS;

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

  if (!Number.isFinite(a0) || Math.abs(a0) <= 1e-12) return BYPASS_COEFFS;
  const out = { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 };
  return Object.values(out).every(Number.isFinite) ? out : BYPASS_COEFFS;
}

/** 使用预计算三角值求取单点 Biquad 幅频响应（dB），避免热循环重复 trig 运算。 */
export function biquadMagnitudeDbFromTrig(
  coeffs: BiquadCoeffs,
  cosW: number,
  sinW: number,
  cos2W: number,
  sin2W: number,
): number {
  const numRe = coeffs.b0 + coeffs.b1 * cosW + coeffs.b2 * cos2W;
  const numIm = -coeffs.b1 * sinW - coeffs.b2 * sin2W;
  const denRe = 1 + coeffs.a1 * cosW + coeffs.a2 * cos2W;
  const denIm = -coeffs.a1 * sinW - coeffs.a2 * sin2W;

  const numMagSq = numRe * numRe + numIm * numIm;
  const denMagSq = Math.max(RBJ_MAG_SQ_FLOOR, denRe * denRe + denIm * denIm);
  return RBJ_DECIBEL_POWER_SCALE * Math.log10(Math.max(RBJ_MAG_SQ_FLOOR, numMagSq / denMagSq));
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
  return biquadMagnitudeDbFromTrig(
    coeffs,
    Math.cos(w),
    Math.sin(w),
    Math.cos(2 * w),
    Math.sin(2 * w),
  );
}

function isBypassCoeffs(coeffs: BiquadCoeffs): boolean {
  return (
    coeffs.b0 === 1 && coeffs.b1 === 0 && coeffs.b2 === 0 && coeffs.a1 === 0 && coeffs.a2 === 0
  );
}

/**
 * 18 段 PEQ 单段增量求值缓存：
 * 拖拽某 1 段时仅重算该段 Biquad 响应并做差分叠加，其余未变更段零三角与零 log10 开销；
 * 定期重累加防止连续数千帧浮点漂移，保持与全量级联误差严格 < 1e-9 dB。
 */
export class PeqBandDeltaCache {
  private sampleRateHz = 0;
  private sampleCount = 0;
  private lut: LogFreqTrigLut | null = null;
  private bandKeys: string[] = [];
  private bandResponses: Float64Array[] = [];
  private totalPeqDb = new Float64Array(0);
  private incrementalOpsSinceResum = 0;
  private _lastRecomputedBandCount = 0;

  get lastRecomputedBandCount(): number {
    return this._lastRecomputedBandCount;
  }

  update(
    bands: readonly PeqBandLike[],
    sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
    sampleCount: number = WORKBENCH_DEFAULT_SAMPLE_COUNT,
  ): {
    lut: LogFreqTrigLut;
    totalPeqDb: Float64Array;
    recomputedBands: number;
  } {
    const safeRate =
      Number.isFinite(sampleRateHz) && sampleRateHz > 0
        ? sampleRateHz
        : AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ;
    const safeCount = Math.max(16, Math.floor(sampleCount));

    const needsFullRebuild =
      this.lut === null ||
      this.sampleRateHz !== safeRate ||
      this.sampleCount !== safeCount ||
      this.bandKeys.length !== bands.length;

    if (needsFullRebuild || this.lut === null) {
      const lut = getLogFreqTrigLut(PEQ_LIMITS.FREQ_MIN, PEQ_LIMITS.FREQ_MAX, safeCount, safeRate);
      this.lut = lut;
      this.sampleRateHz = safeRate;
      this.sampleCount = safeCount;
      this.bandKeys = new Array<string>(bands.length);
      this.bandResponses = new Array<Float64Array>(bands.length);
      this.totalPeqDb = new Float64Array(safeCount);
      this.incrementalOpsSinceResum = 0;

      const { cosW, sinW, cos2W, sin2W } = lut;
      for (let b = 0; b < bands.length; b++) {
        const band = bands[b];
        this.bandKeys[b] = buildBandSignature(band);
        const resp = new Float64Array(safeCount);
        const coeffs = computeBiquadCoeffs(band, safeRate);
        if (!isBypassCoeffs(coeffs)) {
          for (let i = 0; i < safeCount; i++) {
            const db = biquadMagnitudeDbFromTrig(coeffs, cosW[i], sinW[i], cos2W[i], sin2W[i]);
            resp[i] = db;
            this.totalPeqDb[i] += db;
          }
        }
        this.bandResponses[b] = resp;
      }

      this._lastRecomputedBandCount = bands.length;
      return { lut, totalPeqDb: this.totalPeqDb, recomputedBands: bands.length };
    }

    const lut = this.lut;
    const { cosW, sinW, cos2W, sin2W } = lut;
    let recomputed = 0;
    let needsResum = false;

    for (let b = 0; b < bands.length; b++) {
      const band = bands[b];
      const nextKey = buildBandSignature(band);
      if (nextKey === this.bandKeys[b]) continue;
      this.bandKeys[b] = nextKey;
      recomputed += 1;

      const resp = this.bandResponses[b];
      const coeffs = computeBiquadCoeffs(band, safeRate);
      if (isBypassCoeffs(coeffs)) {
        for (let i = 0; i < safeCount; i++) {
          this.totalPeqDb[i] -= resp[i];
          resp[i] = 0;
          if (!Number.isFinite(this.totalPeqDb[i])) needsResum = true;
        }
      } else {
        for (let i = 0; i < safeCount; i++) {
          const rawDb = biquadMagnitudeDbFromTrig(coeffs, cosW[i], sinW[i], cos2W[i], sin2W[i]);
          const nextDb = Number.isFinite(rawDb) ? rawDb : 0;
          this.totalPeqDb[i] += nextDb - resp[i];
          resp[i] = nextDb;
          if (!Number.isFinite(this.totalPeqDb[i])) needsResum = true;
        }
      }
    }

    if (recomputed > 0) {
      this.incrementalOpsSinceResum += recomputed;
      if (needsResum || this.incrementalOpsSinceResum >= 128) this.resumTotal();
    }

    this._lastRecomputedBandCount = recomputed;
    return { lut, totalPeqDb: this.totalPeqDb, recomputedBands: recomputed };
  }

  getBandResponse(index: number): Float64Array | null {
    if (index < 0 || index >= this.bandResponses.length) return null;
    return this.bandResponses[index] ?? null;
  }

  private resumTotal(): void {
    this.totalPeqDb.fill(0);
    for (let b = 0; b < this.bandResponses.length; b++) {
      const resp = this.bandResponses[b];
      for (let i = 0; i < this.sampleCount; i++) {
        this.totalPeqDb[i] += resp[i];
      }
    }
    this.incrementalOpsSinceResum = 0;
  }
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

export interface HeadroomAnalysis {
  peakBoostDb: number;
  peakFreqHz: number;
  netPeakDb: number;
  suggestedPreGainDb: number;
  isClipping: boolean;
}

/**
 * 扫描全频段（20 Hz..Nyquist）与各激活频段中心频点，计算 0 dBFS 峰值削波余量分析。
 * `netPeakDb = peakBoostDb + preGainDb > 0.05` 时触发 `isClipping` 预警，
 * `suggestedPreGainDb` 向上取整至 0.1 dB 负值步进，确保应用后严格零削波。
 */
export function analyzeHeadroom(
  bands: readonly PeqBandLike[],
  preGainDb: number,
  sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
): HeadroomAnalysis {
  const safePreGain = clampPreGainDb(preGainDb);
  if (bands.length === 0 || !Number.isFinite(sampleRateHz) || sampleRateHz <= 0) {
    return {
      peakBoostDb: 0,
      peakFreqHz: 1_000,
      netPeakDb: safePreGain,
      suggestedPreGainDb: 0,
      isClipping: false,
    };
  }

  const coeffsList = bands.map((band) => computeBiquadCoeffs(band, sampleRateHz));
  const activeCoeffs = coeffsList.filter((c) => !isBypassCoeffs(c));
  const nyquistCap = Math.min(sampleRateHz * RBJ_SCAN_NYQUIST_RATIO, PEQ_LIMITS.FREQ_MAX);
  const lut = getLogFreqTrigLut(
    PEQ_LIMITS.FREQ_MIN,
    Math.max(PEQ_LIMITS.FREQ_MIN, nyquistCap),
    RBJ_SCAN_STEPS + 1,
    sampleRateHz,
  );
  let peakBoostDb = 0;
  let peakFreqHz = 1_000;

  if (activeCoeffs.length > 0) {
    const { freqsHz, cosW, sinW, cos2W, sin2W } = lut;
    for (let i = 0; i < freqsHz.length; i++) {
      let total = 0;
      const cw = cosW[i];
      const sw = sinW[i];
      const c2w = cos2W[i];
      const s2w = sin2W[i];
      for (let c = 0; c < activeCoeffs.length; c++) {
        total += biquadMagnitudeDbFromTrig(activeCoeffs[c], cw, sw, c2w, s2w);
      }
      if (total > peakBoostDb) {
        peakBoostDb = total;
        peakFreqHz = freqsHz[i];
      }
    }

    for (const band of bands) {
      if (band.enabled !== false && band.filter_type !== 'Off') {
        const freq = Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(nyquistCap, band.freq_hz));
        const w = (2 * Math.PI * freq) / sampleRateHz;
        const cw = Math.cos(w);
        const sw = Math.sin(w);
        const c2w = Math.cos(2 * w);
        const s2w = Math.sin(2 * w);
        let total = 0;
        for (let c = 0; c < activeCoeffs.length; c++) {
          total += biquadMagnitudeDbFromTrig(activeCoeffs[c], cw, sw, c2w, s2w);
        }
        if (total > peakBoostDb) {
          peakBoostDb = total;
          peakFreqHz = freq;
        }
      }
    }
  }

  const suggestedPreGainDb =
    peakBoostDb <= RBJ_HEADROOM_CEIL_EPSILON
      ? 0
      : clampPreGainDb(
          -Math.ceil((peakBoostDb - RBJ_HEADROOM_CEIL_EPSILON) * RBJ_HEADROOM_ROUND_SCALE) /
            RBJ_HEADROOM_ROUND_SCALE,
        );
  const normalizedSuggested = suggestedPreGainDb === 0 ? 0 : suggestedPreGainDb;
  const netPeakDb = peakBoostDb + safePreGain;

  return {
    peakBoostDb,
    peakFreqHz: Math.round(peakFreqHz),
    netPeakDb,
    suggestedPreGainDb: normalizedSuggested,
    isClipping: netPeakDb > HEADROOM_CLIPPING_THRESHOLD_DB,
  };
}

/** 扫描 `20–80 Hz` 低频段级联幅频响应，返回区间内最大正增益 dB（供音量适配建议引擎消费）。 */
export function analyzeSubBassBoostDb(
  bands: readonly PeqBandLike[],
  sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
): number {
  if (bands.length === 0 || !Number.isFinite(sampleRateHz) || sampleRateHz <= 0) {
    return 0;
  }
  const activeCoeffs = bands
    .map((band) => computeBiquadCoeffs(band, sampleRateHz))
    .filter((c) => !isBypassCoeffs(c));
  if (activeCoeffs.length === 0) {
    return 0;
  }
  const nyquistCap = Math.min(sampleRateHz * RBJ_SCAN_NYQUIST_RATIO, RBJ_SUB_BASS_MAX_HZ);
  if (nyquistCap < RBJ_SUB_BASS_MIN_HZ) {
    return 0;
  }

  const lut = getLogFreqTrigLut(
    RBJ_SUB_BASS_MIN_HZ,
    nyquistCap,
    RBJ_SUB_BASS_SCAN_STEPS + 1,
    sampleRateHz,
  );
  const { cosW, sinW, cos2W, sin2W } = lut;
  let maxBoostDb = 0;

  for (let i = 0; i < lut.freqsHz.length; i++) {
    let total = 0;
    const cw = cosW[i];
    const sw = sinW[i];
    const c2w = cos2W[i];
    const s2w = sin2W[i];
    for (let c = 0; c < activeCoeffs.length; c++) {
      total += biquadMagnitudeDbFromTrig(activeCoeffs[c], cw, sw, c2w, s2w);
    }
    if (total > maxBoostDb) {
      maxBoostDb = total;
    }
  }

  for (const band of bands) {
    if (
      band.enabled !== false &&
      band.filter_type !== 'Off' &&
      band.freq_hz >= RBJ_SUB_BASS_MIN_HZ &&
      band.freq_hz <= nyquistCap
    ) {
      const w = (2 * Math.PI * band.freq_hz) / sampleRateHz;
      const cw = Math.cos(w);
      const sw = Math.sin(w);
      const c2w = Math.cos(2 * w);
      const s2w = Math.sin(2 * w);
      let total = 0;
      for (let c = 0; c < activeCoeffs.length; c++) {
        total += biquadMagnitudeDbFromTrig(activeCoeffs[c], cw, sw, c2w, s2w);
      }
      if (total > maxBoostDb) {
        maxBoostDb = total;
      }
    }
  }

  return maxBoostDb;
}

/** 校验单段 PEQ 滤波器参数是否全部落在 MM3A 硬件物理边界内。 */
export function isValidPeqBand(band: PeqBandLike): boolean {
  return (
    VALID_FILTER_TYPES.has(band.filter_type) &&
    Number.isFinite(band.freq_hz) &&
    band.freq_hz >= PEQ_LIMITS.FREQ_MIN &&
    band.freq_hz <= PEQ_LIMITS.FREQ_MAX &&
    Number.isFinite(band.q) &&
    band.q >= PEQ_LIMITS.Q_MIN &&
    band.q <= PEQ_LIMITS.Q_MAX &&
    Number.isFinite(band.gain_db) &&
    band.gain_db >= PEQ_LIMITS.GAIN_MIN &&
    band.gain_db <= PEQ_LIMITS.GAIN_MAX
  );
}

/** 将启用段按 `freq_hz` 升序排列在前、关闭/`Off` 段排在后，并重新编号 `index: 0..n-1`。 */
export function sortBandsByFrequency<T extends PeqBandLike>(bands: readonly T[]): T[] {
  const isActive = (band: T): boolean => band.enabled !== false && band.filter_type !== 'Off';
  const sorted = [...bands].sort((a, b) => {
    const aActive = isActive(a);
    const bActive = isActive(b);
    if (aActive !== bActive) {
      return aActive ? -1 : 1;
    }
    if (a.freq_hz !== b.freq_hz) {
      return a.freq_hz - b.freq_hz;
    }
    return a.index - b.index;
  });
  return sorted.map((band, index) => ({ ...band, index }));
}

export function recommendedPreGainDb(
  bands: readonly PeqBandLike[],
  sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
): number {
  return analyzeHeadroom(bands, 0, sampleRateHz).suggestedPreGainDb;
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
  /** 可选单段增量缓存，传入后拖拽单段仅重算 1 段而非全部 N 段。 */
  deltaCache?: PeqBandDeltaCache;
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
 * - `relative` 模式以 `0 dB` 为中心展示纯均衡响应；
 * - 内部全程复用预计算三角查表，传入 `deltaCache` 时进一步启用单段增量叠加。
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

  const selectedIdx =
    options.selectedBandIndex !== undefined &&
    options.selectedBandIndex !== null &&
    options.selectedBandIndex >= 0 &&
    options.selectedBandIndex < options.bands.length
      ? options.selectedBandIndex
      : null;

  let lut: LogFreqTrigLut;
  let cachedTotalPeq: Float64Array | null = null;
  let cachedSelectedBand: Float64Array | null = null;
  let activeBandCoeffs: BiquadCoeffs[] | null = null;
  let selectedCoeffs: BiquadCoeffs | null = null;

  if (options.deltaCache) {
    const updated = options.deltaCache.update(options.bands, sampleRateHz, sampleCount);
    lut = updated.lut;
    cachedTotalPeq = updated.totalPeqDb;
    if (selectedIdx !== null) {
      cachedSelectedBand = options.deltaCache.getBandResponse(selectedIdx);
    }
  } else {
    lut = getLogFreqTrigLut(PEQ_LIMITS.FREQ_MIN, PEQ_LIMITS.FREQ_MAX, sampleCount, sampleRateHz);
    const bandCoeffs = options.bands.map((band) => computeBiquadCoeffs(band, sampleRateHz));
    activeBandCoeffs = bandCoeffs.filter((c) => !isBypassCoeffs(c));
    selectedCoeffs = selectedIdx !== null ? bandCoeffs[selectedIdx] : null;
  }

  const stashCoeffs =
    options.stashBands && options.stashBands.length > 0
      ? options.stashBands
          .map((band) => computeBiquadCoeffs(band, sampleRateHz))
          .filter((c) => !isBypassCoeffs(c))
      : null;

  const { freqsHz: lutFreqs, cosW, sinW, cos2W, sin2W } = lut;
  const freqsHz: number[] = new Array(sampleCount);
  const peqDb: number[] = new Array(sampleCount);
  const originalDb: number[] = new Array(sampleCount);
  const equalizedDb: number[] = new Array(sampleCount);
  const targetDb = sortedTarget ? new Array<number>(sampleCount) : undefined;
  const stashEqualizedDb =
    options.stashBands && options.stashBands.length > 0
      ? new Array<number>(sampleCount)
      : undefined;
  const selectedBandDb = selectedIdx !== null ? new Array<number>(sampleCount) : undefined;

  for (let i = 0; i < sampleCount; i++) {
    const freq = lutFreqs[i];
    freqsHz[i] = freq;
    const cw = cosW[i];
    const sw = sinW[i];
    const c2w = cos2W[i];
    const s2w = sin2W[i];

    let peq = 0;
    if (cachedTotalPeq) {
      peq = cachedTotalPeq[i];
    } else if (activeBandCoeffs) {
      for (let c = 0; c < activeBandCoeffs.length; c++) {
        peq += biquadMagnitudeDbFromTrig(activeBandCoeffs[c], cw, sw, c2w, s2w);
      }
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

    if (stashEqualizedDb) {
      let stashPeq = 0;
      if (stashCoeffs) {
        for (let c = 0; c < stashCoeffs.length; c++) {
          stashPeq += biquadMagnitudeDbFromTrig(stashCoeffs[c], cw, sw, c2w, s2w);
        }
      }
      stashEqualizedDb[i] = isAbsolute ? orig + stashPeq : stashPeq;
    }

    if (selectedBandDb) {
      if (cachedSelectedBand) {
        selectedBandDb[i] = cachedSelectedBand[i];
      } else if (selectedCoeffs && !isBypassCoeffs(selectedCoeffs)) {
        selectedBandDb[i] = biquadMagnitudeDbFromTrig(selectedCoeffs, cw, sw, c2w, s2w);
      } else {
        selectedBandDb[i] = 0;
      }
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

  const cacheKey = buildMiniSparklineCacheKey(bands, rate, count);
  const cached = miniSparklineCache.get(cacheKey);
  if (cached) {
    miniSparklineCache.delete(cacheKey);
    miniSparklineCache.set(cacheKey, cached);
    return cached;
  }

  const activeCoeffs = bands
    .map((band) => computeBiquadCoeffs(band, rate))
    .filter((c) => !isBypassCoeffs(c));
  const lut = getLogFreqTrigLut(PEQ_LIMITS.FREQ_MIN, PEQ_LIMITS.FREQ_MAX, count, rate);
  const { cosW, sinW, cos2W, sin2W } = lut;

  const points: Array<{ x: number; y: number }> = new Array(count);
  let minDb = Number.POSITIVE_INFINITY;
  let maxDb = Number.NEGATIVE_INFINITY;

  for (let i = 0; i < count; i++) {
    const x = count > 1 ? i / (count - 1) : 0;
    let y = 0;
    if (activeCoeffs.length > 0) {
      const cw = cosW[i];
      const sw = sinW[i];
      const c2w = cos2W[i];
      const s2w = sin2W[i];
      for (let c = 0; c < activeCoeffs.length; c++) {
        y += biquadMagnitudeDbFromTrig(activeCoeffs[c], cw, sw, c2w, s2w);
      }
    }
    points[i] = { x, y };
    if (y < minDb) minDb = y;
    if (y > maxDb) maxDb = y;
  }

  const sample: MiniSparklineSample = {
    points,
    minDb: Number.isFinite(minDb) ? minDb : 0,
    maxDb: Number.isFinite(maxDb) ? maxDb : 0,
  };
  if (miniSparklineCache.size >= SPARKLINE_CACHE_MAX_ENTRIES) {
    const oldestKey = miniSparklineCache.keys().next().value;
    if (oldestKey !== undefined) {
      miniSparklineCache.delete(oldestKey);
    }
  }
  miniSparklineCache.set(cacheKey, sample);
  return sample;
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

    const isPassFilter = band.filter_type === 'LowPass' || band.filter_type === 'HighPass';
    if (isActive) {
      activeSeq += 1;
      lines.push(
        isPassFilter
          ? `Filter ${activeSeq}: ON ${code} Fc ${freq} Hz Q ${q.toFixed(3)}`
          : `Filter ${activeSeq}: ON ${code} Fc ${freq} Hz Gain ${gain.toFixed(1)} dB Q ${q.toFixed(3)}`,
      );
    } else {
      lines.push(
        isPassFilter
          ? `# Bypassed Band ${idx + 1}: OFF ${code} Fc ${freq} Hz Q ${q.toFixed(3)}`
          : `# Bypassed Band ${idx + 1}: OFF ${code} Fc ${freq} Hz Gain ${gain.toFixed(1)} dB Q ${q.toFixed(3)}`,
      );
    }
  }

  return lines.join('\n');
}
