import { AUDIO_DEFAULTS, clampPreGainDb, PEQ_LIMITS, resolveMasterVolumeMax } from './constants';
import {
  analyzeSubBassBoostDb,
  biquadMagnitudeDb,
  computeBiquadCoeffs,
  type PeqBandLike,
} from './peq-math';
import type { FilterType, PeqBand } from './types';

export type Mm3aPresetCategory =
  'nearfield' | 'high_volume' | 'low_volume' | 'media_vocal' | 'gaming' | 'reference';

export type Mm3aVolumeBand = 'any' | 'low_mid' | 'high_spl';

export type VolumeAdaptationAdvice = 'none' | 'suggest_high_spl' | 'suggest_low_vol';

export interface Mm3aCuratedPreset {
  readonly id: string;
  readonly category: Mm3aPresetCategory;
  readonly activeBandCount: number;
  readonly volumeBand: Mm3aVolumeBand;
  readonly recommendedVolumeRange: string;
  readonly preGainDb: number;
  readonly bands: readonly PeqBand[];
}

export const MM3A_PRESET_CATEGORIES: readonly Mm3aPresetCategory[] = [
  'nearfield',
  'reference',
  'low_volume',
  'high_volume',
  'media_vocal',
  'gaming',
] as const;

interface ActiveBandSpec {
  readonly filter_type: Exclude<FilterType, 'Off'>;
  readonly freq_hz: number;
  readonly gain_db: number;
  readonly q: number;
}

function buildNormalizedEightBands(activeBands: readonly ActiveBandSpec[]): readonly PeqBand[] {
  const result: PeqBand[] = [];
  for (let index = 0; index < PEQ_LIMITS.BAND_COUNT; index++) {
    const spec = activeBands[index];
    if (spec) {
      result.push({
        index,
        freq_hz: spec.freq_hz,
        q: spec.q,
        gain_db: spec.gain_db,
        filter_type: spec.filter_type,
      });
    } else {
      result.push({
        index,
        freq_hz: 1_000,
        q: 0.75,
        gain_db: 0.0,
        filter_type: 'Peaking',
      });
    }
  }
  return result;
}

function definePreset(spec: {
  id: string;
  category: Mm3aPresetCategory;
  volumeBand: Mm3aVolumeBand;
  recommendedVolumeRange: string;
  preGainDb: number;
  activeBands: readonly ActiveBandSpec[];
}): Mm3aCuratedPreset {
  return {
    id: spec.id,
    category: spec.category,
    activeBandCount: spec.activeBands.length,
    volumeBand: spec.volumeBand,
    recommendedVolumeRange: spec.recommendedVolumeRange,
    preGainDb: clampPreGainDb(spec.preGainDb),
    bands: buildNormalizedEightBands(spec.activeBands),
  };
}

/**
 * MM3A 专属 13 套专业声学预设唯一真相源。
 * 全部参数严格落在硬件 8 段 PEQ（6 种滤波器、`PRE_GAIN <= 0 dB`）能力边界内，
 * 并经 48 kHz RBJ 双二阶级联峰值验证零削波。
 */
export const MM3A_CURATED_PRESETS: readonly Mm3aCuratedPreset[] = [
  definePreset({
    id: 'mm3a_desktop_minimal_2b',
    category: 'nearfield',
    volumeBand: 'any',
    recommendedVolumeRange: '5%–100%',
    preGainDb: 0.0,
    activeBands: [
      { filter_type: 'Peaking', freq_hz: 160, gain_db: -3.0, q: 2.0 },
      { filter_type: 'Peaking', freq_hz: 320, gain_db: -1.2, q: 1.4 },
    ],
  }),
  definePreset({
    id: 'mm3a_near_wall_3b',
    category: 'nearfield',
    volumeBand: 'any',
    recommendedVolumeRange: '5%–100%',
    preGainDb: -1.0,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 55, gain_db: 0.0, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 150, gain_db: -3.5, q: 2.4 },
      { filter_type: 'HighShelf', freq_hz: 11_000, gain_db: 1.0, q: 0.71 },
    ],
  }),
  definePreset({
    id: 'mm3a_driver_safe_balance_4b',
    category: 'nearfield',
    volumeBand: 'low_mid',
    recommendedVolumeRange: '5%–75%',
    preGainDb: -0.2,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 42, gain_db: 0.0, q: 0.71 },
      { filter_type: 'LowShelf', freq_hz: 68, gain_db: 1.8, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 155, gain_db: -3.2, q: 2.2 },
      { filter_type: 'Peaking', freq_hz: 280, gain_db: -1.4, q: 1.5 },
    ],
  }),
  definePreset({
    id: 'mm3a_warm_studio_5b',
    category: 'reference',
    volumeBand: 'any',
    recommendedVolumeRange: '5%–100%',
    preGainDb: -2.0,
    activeBands: [
      { filter_type: 'LowShelf', freq_hz: 60, gain_db: 2.0, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 165, gain_db: -2.6, q: 2.0 },
      { filter_type: 'Peaking', freq_hz: 340, gain_db: -1.0, q: 1.4 },
      { filter_type: 'Peaking', freq_hz: 3_200, gain_db: -0.8, q: 1.6 },
      { filter_type: 'HighShelf', freq_hz: 10_000, gain_db: -1.5, q: 0.71 },
    ],
  }),
  definePreset({
    id: 'mm3a_controlled_sub_6b',
    category: 'low_volume',
    volumeBand: 'low_mid',
    recommendedVolumeRange: '5%–75%',
    preGainDb: -0.8,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 44, gain_db: 0.0, q: 0.71 },
      { filter_type: 'LowShelf', freq_hz: 56, gain_db: 3.5, q: 0.75 },
      { filter_type: 'Peaking', freq_hz: 135, gain_db: -2.2, q: 2.0 },
      { filter_type: 'Peaking', freq_hz: 260, gain_db: -1.2, q: 1.6 },
      { filter_type: 'Peaking', freq_hz: 2_400, gain_db: 0.6, q: 1.4 },
      { filter_type: 'HighShelf', freq_hz: 11_500, gain_db: 0.8, q: 0.71 },
    ],
  }),
  definePreset({
    id: 'mm3a_vocal_podcast_6b',
    category: 'media_vocal',
    volumeBand: 'any',
    recommendedVolumeRange: '5%–100%',
    preGainDb: -2.6,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 72, gain_db: 0.0, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 180, gain_db: -2.2, q: 1.6 },
      { filter_type: 'Peaking', freq_hz: 350, gain_db: -1.5, q: 1.4 },
      { filter_type: 'Peaking', freq_hz: 2_200, gain_db: 2.2, q: 1.3 },
      { filter_type: 'Peaking', freq_hz: 3_800, gain_db: 1.4, q: 1.5 },
      { filter_type: 'Peaking', freq_hz: 6_800, gain_db: -2.0, q: 3.2 },
    ],
  }),
  definePreset({
    id: 'mm3a_cinema_dialogue_6b',
    category: 'media_vocal',
    volumeBand: 'any',
    recommendedVolumeRange: '5%–75%',
    preGainDb: -3.2,
    activeBands: [
      { filter_type: 'LowShelf', freq_hz: 55, gain_db: 3.2, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 140, gain_db: -1.8, q: 1.8 },
      { filter_type: 'Peaking', freq_hz: 280, gain_db: -1.2, q: 1.4 },
      { filter_type: 'Peaking', freq_hz: 1_900, gain_db: 1.8, q: 1.2 },
      { filter_type: 'Peaking', freq_hz: 4_500, gain_db: 1.2, q: 1.5 },
      { filter_type: 'HighShelf', freq_hz: 12_000, gain_db: 1.5, q: 0.71 },
    ],
  }),
  definePreset({
    id: 'mm3a_late_night_loudness_6b',
    category: 'low_volume',
    volumeBand: 'low_mid',
    recommendedVolumeRange: '5%–50%',
    preGainDb: -4.0,
    activeBands: [
      { filter_type: 'LowShelf', freq_hz: 62, gain_db: 4.0, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 125, gain_db: 1.5, q: 1.3 },
      { filter_type: 'Peaking', freq_hz: 290, gain_db: -1.4, q: 1.5 },
      { filter_type: 'Peaking', freq_hz: 2_500, gain_db: 1.0, q: 1.2 },
      { filter_type: 'Peaking', freq_hz: 7_200, gain_db: -0.8, q: 2.0 },
      { filter_type: 'HighShelf', freq_hz: 11_000, gain_db: 2.2, q: 0.71 },
    ],
  }),
  definePreset({
    id: 'mm3a_fps_imaging_7b',
    category: 'gaming',
    volumeBand: 'any',
    recommendedVolumeRange: '5%–100%',
    preGainDb: -3.4,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 80, gain_db: 0.0, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 150, gain_db: -3.2, q: 1.8 },
      { filter_type: 'Peaking', freq_hz: 310, gain_db: -1.8, q: 1.4 },
      { filter_type: 'Peaking', freq_hz: 1_100, gain_db: 0.6, q: 1.1 },
      { filter_type: 'Peaking', freq_hz: 2_100, gain_db: 2.5, q: 1.6 },
      { filter_type: 'Peaking', freq_hz: 4_400, gain_db: 3.0, q: 1.8 },
      { filter_type: 'HighShelf', freq_hz: 13_000, gain_db: -1.2, q: 0.71 },
    ],
  }),
  definePreset({
    id: 'mm3a_vdsf_reference_8b',
    category: 'reference',
    volumeBand: 'any',
    recommendedVolumeRange: '5%–100%',
    preGainDb: -0.6,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 42, gain_db: 0.0, q: 0.71 },
      { filter_type: 'LowShelf', freq_hz: 58, gain_db: 2.0, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 155, gain_db: -2.8, q: 2.2 },
      { filter_type: 'Peaking', freq_hz: 270, gain_db: -1.3, q: 1.6 },
      { filter_type: 'Peaking', freq_hz: 550, gain_db: 0.3, q: 1.1 },
      { filter_type: 'Peaking', freq_hz: 2_400, gain_db: 0.6, q: 1.4 },
      { filter_type: 'Peaking', freq_hz: 6_400, gain_db: -0.6, q: 2.2 },
      { filter_type: 'HighShelf', freq_hz: 11_500, gain_db: -0.8, q: 0.71 },
    ],
  }),
  definePreset({
    id: 'mm3a_high_spl_guard_6b',
    category: 'high_volume',
    volumeBand: 'high_spl',
    recommendedVolumeRange: '80%–100%',
    preGainDb: 0.0,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 58, gain_db: 0.0, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 64, gain_db: -2.5, q: 1.4 },
      { filter_type: 'Peaking', freq_hz: 160, gain_db: -2.4, q: 2.0 },
      { filter_type: 'Peaking', freq_hz: 320, gain_db: -1.2, q: 1.4 },
      { filter_type: 'Peaking', freq_hz: 2_900, gain_db: -1.8, q: 1.4 },
      { filter_type: 'Peaking', freq_hz: 6_500, gain_db: -0.8, q: 2.0 },
    ],
  }),
  definePreset({
    id: 'mm3a_high_spl_max_clean_7b',
    category: 'high_volume',
    volumeBand: 'high_spl',
    recommendedVolumeRange: '80%–100%',
    preGainDb: 0.0,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 65, gain_db: 0.0, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 72, gain_db: -3.2, q: 1.2 },
      { filter_type: 'Peaking', freq_hz: 145, gain_db: -2.8, q: 2.2 },
      { filter_type: 'Peaking', freq_hz: 280, gain_db: -1.6, q: 1.5 },
      { filter_type: 'Peaking', freq_hz: 2_400, gain_db: -1.6, q: 1.5 },
      { filter_type: 'Peaking', freq_hz: 3_600, gain_db: -2.2, q: 1.8 },
      { filter_type: 'HighShelf', freq_hz: 10_500, gain_db: -1.0, q: 0.71 },
    ],
  }),
  definePreset({
    id: 'mm3a_low_vol_precision_6b',
    category: 'low_volume',
    volumeBand: 'low_mid',
    recommendedVolumeRange: '5%–50%',
    preGainDb: -1.6,
    activeBands: [
      { filter_type: 'HighPass', freq_hz: 42, gain_db: 0.0, q: 0.71 },
      { filter_type: 'LowShelf', freq_hz: 60, gain_db: 2.8, q: 0.71 },
      { filter_type: 'Peaking', freq_hz: 165, gain_db: -2.0, q: 2.0 },
      { filter_type: 'Peaking', freq_hz: 1_200, gain_db: 0.4, q: 1.1 },
      { filter_type: 'Peaking', freq_hz: 2_600, gain_db: 0.7, q: 1.4 },
      { filter_type: 'HighShelf', freq_hz: 11_500, gain_db: 1.6, q: 0.71 },
    ],
  }),
] as const;

const PRESET_BY_ID = new Map<string, Mm3aCuratedPreset>(
  MM3A_CURATED_PRESETS.map((preset) => [preset.id, preset]),
);

export function getMm3aPresetById(id: string): Mm3aCuratedPreset | undefined {
  return PRESET_BY_ID.get(id);
}

export const VOLUME_HIGH_SPL_RATIO = 0.8;
export const VOLUME_LOW_LOUDNESS_RATIO = 0.5;
const HIGH_SPL_SUB_BASS_BOOST_LIMIT_DB = 2.0;
const FLAT_RESPONSE_TOLERANCE_DB = 0.8;
const FLAT_PRE_GAIN_MIN_DB = -1.0;
const FLAT_SCAN_STEPS = 64;

function maxAbsCascadeMagnitudeDb(bands: readonly PeqBandLike[], sampleRateHz: number): number {
  if (bands.length === 0 || !Number.isFinite(sampleRateHz) || sampleRateHz <= 0) {
    return 0;
  }
  const coeffsList = bands.map((band) => computeBiquadCoeffs(band, sampleRateHz));
  const nyquistCap = Math.min(sampleRateHz * 0.495, PEQ_LIMITS.FREQ_MAX);
  const logMin = Math.log(PEQ_LIMITS.FREQ_MIN);
  const logMax = Math.log(Math.max(PEQ_LIMITS.FREQ_MIN, nyquistCap));
  let maxAbs = 0;

  for (let i = 0; i <= FLAT_SCAN_STEPS; i++) {
    const freq = Math.exp(logMin + (i / FLAT_SCAN_STEPS) * (logMax - logMin));
    let total = 0;
    for (const coeffs of coeffsList) {
      total += biquadMagnitudeDb(coeffs, freq, sampleRateHz);
    }
    const absVal = Math.abs(total);
    if (absVal > maxAbs) maxAbs = absVal;
  }

  for (const band of bands) {
    if (band.enabled !== false && band.filter_type !== 'Off') {
      const freq = Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(nyquistCap, band.freq_hz));
      let total = 0;
      for (const coeffs of coeffsList) {
        total += biquadMagnitudeDb(coeffs, freq, sampleRateHz);
      }
      const absVal = Math.abs(total);
      if (absVal > maxAbs) maxAbs = absVal;
    }
  }

  return maxAbs;
}

/**
 * 结合当前主音量相对比例与 PEQ 频响特征给出 MM3A 音量段适配建议（同时适配 16 档与 100 档精细主音量）：
 * - 高音量（`>= 80%`，如 `>= 13/16` 或 `>= 80/100`）且 `20–80 Hz` 级联净增 `> 2.0 dB` 时建议切换高声压保护方案；
 * - 低音量（`<= 50%`，如 `<= 8/16` 或 `<= 50/100`）且全频响应基本平直时建议启用低音量响度补偿方案；
 * - 其余情况返回 `'none'`。
 */
export function evaluateVolumeAdaptationAdvice(
  volumeSteps: number,
  bands: readonly PeqBandLike[],
  preGainDb: number,
  sampleRateHz: number = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
  maxVolumeSteps: number = PEQ_LIMITS.MASTER_VOL_MAX,
): VolumeAdaptationAdvice {
  if (!Number.isFinite(volumeSteps)) {
    return 'none';
  }
  const safeMax = resolveMasterVolumeMax(maxVolumeSteps);
  const ratio = volumeSteps / safeMax;
  const safePreGain = clampPreGainDb(preGainDb);
  if (ratio >= VOLUME_HIGH_SPL_RATIO) {
    const subBassBoostDb = analyzeSubBassBoostDb(bands, sampleRateHz);
    if (subBassBoostDb > HIGH_SPL_SUB_BASS_BOOST_LIMIT_DB) {
      return 'suggest_high_spl';
    }
    return 'none';
  }
  if (volumeSteps >= 0 && ratio <= VOLUME_LOW_LOUDNESS_RATIO) {
    if (
      safePreGain >= FLAT_PRE_GAIN_MIN_DB &&
      maxAbsCascadeMagnitudeDb(bands, sampleRateHz) <= FLAT_RESPONSE_TOLERANCE_DB
    ) {
      return 'suggest_low_vol';
    }
  }
  return 'none';
}
