import {
  AUTOEQ_LIMITS,
  clampPreGainDb,
  createFlatPeqBands,
  DEFAULT_PEQ_FREQS_HZ,
  PEQ_LIMITS,
} from '../constants';
import {
  cascadeMagnitudeDb,
  interpolateFrCurveDb,
  parseFrequencyResponseText,
  recommendedPreGainDb,
  serializeBandsToApoText,
} from '../peq-math';
import type { StudioTransport } from '../transport';
import type { AutoEqTargetCurve, FilterType, PeqBand } from '../types';
import { type MockContext, makeError } from './state';

const APO_TYPE_MAP: Record<string, FilterType> = {
  PK: 'Peaking',
  PEQ: 'Peaking',
  LS: 'LowShelf',
  LSC: 'LowShelf',
  HS: 'HighShelf',
  HSC: 'HighShelf',
  LP: 'LowPass',
  LPQ: 'LowPass',
  HP: 'HighPass',
  HPQ: 'HighPass',
};

const targetOffset = (target: AutoEqTargetCurve, f: number): number =>
  target === 'hifi'
    ? f < 120
      ? 1.8
      : f > 6_000
        ? -0.8
        : 0
    : target === 'movie'
      ? f < 100
        ? 3.2
        : f >= 1_000 && f <= 4_000
          ? 1.2
          : 0
      : target === 'vocal'
        ? f < 120
          ? -1.5
          : f >= 1_500 && f <= 4_000
            ? 1.8
            : 0
        : 0;

export function validatePeqBand(band: PeqBand, maxBands: number = PEQ_LIMITS.BAND_COUNT): void {
  const err = (msg: string, details: Record<string, unknown>) => {
    throw makeError('INVALID_ARGS', msg, details);
  };
  if (band.index < 0 || band.index >= maxBands)
    err(`PEQ band index out of range: ${band.index}`, {
      reason: 'peq_band_index_out_of_range',
      index: band.index,
      bandCount: maxBands,
    });
  if (!Number.isFinite(band.q))
    err(`PEQ Q out of range: ${band.q}`, {
      reason: 'peq_q_out_of_range',
      q: band.q,
      minQ: PEQ_LIMITS.Q_MIN,
      maxQ: PEQ_LIMITS.Q_MAX,
    });
  if (!Number.isFinite(band.gain_db))
    err(`PEQ gain out of range: ${band.gain_db} dB`, {
      reason: 'peq_gain_out_of_range',
      gainDb: band.gain_db,
      minDb: PEQ_LIMITS.GAIN_MIN,
      maxDb: PEQ_LIMITS.GAIN_MAX,
    });
  if (band.filter_type === 'Off') return;
  if (band.freq_hz < PEQ_LIMITS.FREQ_MIN || band.freq_hz > PEQ_LIMITS.FREQ_MAX)
    err(`PEQ frequency out of range: ${band.freq_hz} Hz`, {
      reason: 'peq_freq_out_of_range',
      freqHz: band.freq_hz,
      minHz: PEQ_LIMITS.FREQ_MIN,
      maxHz: PEQ_LIMITS.FREQ_MAX,
    });
  if (band.q < PEQ_LIMITS.Q_MIN || band.q > PEQ_LIMITS.Q_MAX)
    err(`PEQ Q out of range: ${band.q}`, {
      reason: 'peq_q_out_of_range',
      q: band.q,
      minQ: PEQ_LIMITS.Q_MIN,
      maxQ: PEQ_LIMITS.Q_MAX,
    });
  if (band.gain_db < PEQ_LIMITS.GAIN_MIN || band.gain_db > PEQ_LIMITS.GAIN_MAX)
    err(`PEQ gain out of range: ${band.gain_db} dB`, {
      reason: 'peq_gain_out_of_range',
      gainDb: band.gain_db,
      minDb: PEQ_LIMITS.GAIN_MIN,
      maxDb: PEQ_LIMITS.GAIN_MAX,
    });
}

export function validatePreGain(preGainDb: number): number {
  if (
    !Number.isFinite(preGainDb) ||
    preGainDb < PEQ_LIMITS.PRE_GAIN_MIN ||
    preGainDb > PEQ_LIMITS.PRE_GAIN_MAX
  ) {
    throw makeError(
      'INVALID_ARGS',
      `PRE_GAIN out of range [${PEQ_LIMITS.PRE_GAIN_MIN}, ${PEQ_LIMITS.PRE_GAIN_MAX}] dB (E-07)`,
      {
        reason: 'pre_gain_out_of_range',
        preGainDb,
        minDb: PEQ_LIMITS.PRE_GAIN_MIN,
        maxDb: PEQ_LIMITS.PRE_GAIN_MAX,
      },
    );
  }
  return Math.round(preGainDb * 100) / 100;
}

/** 对齐 Rust `normalize_display_peq_bands`：升序排列并裁掉索引 `>= 8` 的连续尾部 `Off` 占位段。 */
export function normalizeDisplayPeqBands(bands: readonly PeqBand[]): PeqBand[] {
  const sorted = [...bands]
    .sort((a, b) => a.index - b.index)
    .slice(0, PEQ_LIMITS.WORKBENCH_MAX_BANDS)
    .map((b) => ({ ...b }));
  while (sorted.length > PEQ_LIMITS.BAND_COUNT && sorted[sorted.length - 1]?.filter_type === 'Off')
    sorted.pop();
  return sorted;
}

export type PeqHandlers = Required<
  Pick<
    StudioTransport,
    | 'setEqPreset'
    | 'setPeqBand'
    | 'applyPeqBands'
    | 'setPreGainDb'
    | 'solveAutoEq'
    | 'importApoText'
    | 'exportApoText'
  >
>;

export function createPeqHandlers(ctx: MockContext): PeqHandlers {
  return {
    async setEqPreset(preset) {
      await ctx.beforeRpcCall('setEqPreset');
      // 真实硬件上内置预设槽与 CustomPeq 槽相互独立，切预设不覆写 peqBands / preGainDb。
      return ctx.commit((snap) => {
        snap.eqPreset = preset;
      });
    },
    async setPeqBand(band) {
      await ctx.beforeRpcCall('setPeqBand');
      validatePeqBand(band, ctx.state.capabilities.max_peq_bands);
      return ctx.commit((snap) => {
        snap.eqPreset = 'CustomPeq';
        const next = [...snap.peqBands];
        const idx = next.findIndex((b) => b.index === band.index);
        if (idx >= 0) next[idx] = { ...band };
        else {
          while (next.length <= band.index)
            next.push({
              index: next.length,
              freq_hz: 1_000,
              q: 1.0,
              gain_db: 0,
              filter_type: 'Off',
            });
          next[band.index] = { ...band };
        }
        snap.peqBands = normalizeDisplayPeqBands(next);
      });
    },
    async applyPeqBands(bands, preGainDb, _persist) {
      await ctx.beforeRpcCall('applyPeqBands');
      const maxBands = ctx.state.capabilities.max_peq_bands;
      if (bands.length === 0 || bands.length > maxBands)
        throw makeError('INVALID_ARGS', `PEQ batch requires 1..=${maxBands} bands`, {
          reason: 'peq_band_count_invalid',
          actualCount: bands.length,
          expectedCount: maxBands,
        });
      const validPreGain = validatePreGain(preGainDb);
      const seen = new Set<number>();
      for (const band of bands) {
        validatePeqBand(band, maxBands);
        if (seen.has(band.index))
          throw makeError('INVALID_ARGS', `Duplicate PEQ band index: ${band.index}`, {
            reason: 'peq_band_index_duplicate',
            duplicateIndex: band.index,
          });
        seen.add(band.index);
      }
      return ctx.commit((snap) => {
        snap.eqPreset = 'CustomPeq';
        snap.peqBands = normalizeDisplayPeqBands(bands);
        snap.preGainDb = validPreGain;
      });
    },
    async setPreGainDb(preGainDb) {
      await ctx.beforeRpcCall('setPreGainDb');
      const valid = validatePreGain(preGainDb);
      return ctx.commit((snap) => {
        snap.preGainDb = valid;
      });
    },
    async solveAutoEq(req) {
      await ctx.beforeRpcCall('solveAutoEq');
      if (
        !Number.isFinite(req.maxBoostDb) ||
        req.maxBoostDb < AUTOEQ_LIMITS.MIN_MAX_BOOST_DB ||
        req.maxBoostDb > AUTOEQ_LIMITS.MAX_MAX_BOOST_DB
      )
        throw makeError(
          'INVALID_ARGS',
          `maxBoostDb out of range [${AUTOEQ_LIMITS.MIN_MAX_BOOST_DB}, ${AUTOEQ_LIMITS.MAX_MAX_BOOST_DB}]`,
          { reason: 'autoeq_invalid_max_boost', maxBoostDb: req.maxBoostDb },
        );
      const points = parseFrequencyResponseText(req.measurementText);
      if (points.length < AUTOEQ_LIMITS.MIN_CURVE_POINTS)
        throw makeError(
          'INVALID_ARGS',
          `AutoEQ requires at least ${AUTOEQ_LIMITS.MIN_CURVE_POINTS} valid points`,
          { reason: 'autoeq_insufficient_points', pointCount: points.length },
        );
      const reqMin = req.minFreqHz ?? PEQ_LIMITS.FREQ_MIN;
      const reqMax = req.maxFreqHz ?? PEQ_LIMITS.FREQ_MAX;
      if (
        !Number.isFinite(reqMin) ||
        !Number.isFinite(reqMax) ||
        reqMin < PEQ_LIMITS.FREQ_MIN ||
        reqMax > PEQ_LIMITS.FREQ_MAX ||
        reqMax <= reqMin
      )
        throw makeError(
          'INVALID_ARGS',
          `AutoEQ frequency range invalid: [${reqMin}, ${reqMax}] Hz`,
          {
            reason: 'autoeq_invalid_freq_range',
            minFreqHz: req.minFreqHz,
            maxFreqHz: req.maxFreqHz,
          },
        );
      const sr = req.sampleRateHz ?? ctx.state.stream.sampleRateHz;
      const custom =
        req.customTargetPoints && req.customTargetPoints.length >= AUTOEQ_LIMITS.MIN_CURVE_POINTS
          ? req.customTargetPoints
          : null;
      const lo = Math.max(reqMin, points[0].freqHz);
      const hi = Math.min(reqMax, points[points.length - 1].freqHz, sr * 0.495);
      if (hi <= lo)
        throw makeError('INVALID_ARGS', `No overlapping points in [${reqMin}, ${reqMax}] Hz`, {
          reason: 'autoeq_insufficient_points',
          pointCount: points.length,
        });
      const inRange = points.filter((p) => p.freqHz >= lo && p.freqHz <= hi);
      const scoring =
        inRange.length >= AUTOEQ_LIMITS.MIN_CURVE_POINTS
          ? inRange
          : Array.from({ length: 16 }, (_, i) => {
              const freqHz = Math.exp(Math.log(lo) + (i / 15) * (Math.log(hi) - Math.log(lo)));
              return { freqHz, splDb: interpolateFrCurveDb(points, freqHz) };
            });
      const mean = scoring.reduce((s, p) => s + p.splDb, 0) / scoring.length;
      const anchor = custom ? interpolateFrCurveDb(custom, 500) : 0;
      const targetAt = (f: number) =>
        custom
          ? mean + (interpolateFrCurveDb(custom, f) - anchor)
          : mean + targetOffset(req.targetCurve, f);
      const rms = (fn: (p: { freqHz: number; splDb: number }) => number) =>
        Math.round(Math.sqrt(scoring.reduce((s, p) => s + fn(p) ** 2, 0) / scoring.length) * 100) /
        100;
      const rmsBefore = rms((p) => p.splDb - targetAt(p.freqHz));
      const bounded = req.minFreqHz !== undefined || req.maxFreqHz !== undefined;
      const freqs = bounded
        ? Array.from({ length: PEQ_LIMITS.BAND_COUNT }, (_, i) =>
            Math.max(
              Math.min(Math.ceil(lo), Math.round(hi)),
              Math.min(
                Math.max(Math.floor(hi), Math.round(lo)),
                Math.round(
                  Math.exp(
                    Math.log(lo) +
                      ((i + 0.5) / PEQ_LIMITS.BAND_COUNT) * (Math.log(hi) - Math.log(lo)),
                  ),
                ),
              ),
            ),
          )
        : [...DEFAULT_PEQ_FREQS_HZ];
      const bands: PeqBand[] = freqs.map((freq_hz, index) => {
        const gain_db = Math.max(
          PEQ_LIMITS.GAIN_MIN,
          Math.min(
            req.maxBoostDb,
            Math.round((targetAt(freq_hz) - interpolateFrCurveDb(points, freq_hz)) * 10) / 10,
          ),
        );
        return {
          index,
          freq_hz,
          q: 1.4,
          gain_db,
          filter_type: Math.abs(gain_db) < 0.2 ? 'Off' : 'Peaking',
        };
      });
      const rmsAfter = Math.min(
        rmsBefore,
        rms((p) => p.splDb + cascadeMagnitudeDb(bands, p.freqHz, sr) - targetAt(p.freqHz)),
      );
      return {
        bands,
        recommendedPreGainDb: clampPreGainDb(recommendedPreGainDb(bands, sr)),
        rmsErrorBeforeDb: rmsBefore,
        rmsErrorAfterDb: rmsAfter,
        pointCount: points.length,
        targetCurve: req.targetCurve,
      };
    },
    async importApoText(text) {
      await ctx.beforeRpcCall('importApoText');
      let rawPreampDb: number | null = null;
      const active: PeqBand[] = [];
      for (const rawLine of text.split(/\r?\n/)) {
        const line = rawLine.trim();
        if (!line || line.startsWith('#')) continue;
        const pre = /^Preamp:\s*([+-]?\d+(?:\.\d+)?)\s*dB$/i.exec(line);
        if (pre) {
          rawPreampDb = Number(pre[1]);
          continue;
        }
        const m =
          /^Filter\s+\d+:\s*(ON|OFF)\s+([A-Z]+)\s+Fc\s+(\d+(?:\.\d+)?)\s*Hz(?:\s+Gain\s+([+-]?\d+(?:\.\d+)?)\s*dB)?(?:\s+Q\s+(\d+(?:\.\d+)?))?/i.exec(
            line,
          );
        if (m?.[1].toUpperCase() !== 'ON') continue;
        const filterType = APO_TYPE_MAP[m[2].toUpperCase()];
        if (!filterType)
          throw makeError('INVALID_ARGS', `Unsupported APO filter type: ${m[2].toUpperCase()}`, {
            reason: 'apo_unsupported_filter',
            filterType: m[2].toUpperCase(),
          });
        active.push({
          index: active.length,
          freq_hz: Math.max(
            PEQ_LIMITS.FREQ_MIN,
            Math.min(PEQ_LIMITS.FREQ_MAX, Math.round(Number(m[3]))),
          ),
          q: Math.max(
            PEQ_LIMITS.Q_MIN,
            Math.min(PEQ_LIMITS.Q_MAX, m[5] !== undefined ? Number(m[5]) : 1.0),
          ),
          gain_db: Math.max(
            PEQ_LIMITS.GAIN_MIN,
            Math.min(PEQ_LIMITS.GAIN_MAX, m[4] !== undefined ? Number(m[4]) : 0),
          ),
          filter_type: filterType,
        });
      }
      const maxBands = ctx.state.capabilities.max_peq_bands;
      if (active.length > maxBands)
        throw makeError(
          'INVALID_ARGS',
          `APO document has ${active.length} active filters, exceeding MM3A ${maxBands}-band limit`,
          {
            reason: 'peq_band_count_invalid',
            actualCount: active.length,
            expectedCount: maxBands,
            maxBands,
          },
        );
      if (active.length === 0 && rawPreampDb === null)
        throw makeError('INVALID_ARGS', 'No valid Equalizer APO / REW filters found in text', {
          reason: 'apo_empty_document',
        });
      const bands: PeqBand[] =
        active.length > PEQ_LIMITS.BAND_COUNT
          ? active.map((b, index) => ({ ...b, index }))
          : createFlatPeqBands().map((f, index) =>
              active[index]
                ? { ...active[index], index }
                : { ...f, index, filter_type: 'Off', gain_db: 0 },
            );
      const headroom = recommendedPreGainDb(bands, ctx.state.stream.sampleRateHz);
      const clampedRaw = rawPreampDb === null ? 0 : clampPreGainDb(rawPreampDb);
      return {
        bands,
        rawPreampDb,
        safePreGainDb: clampPreGainDb(Math.min(clampedRaw, headroom)),
        clampedPositivePreamp: rawPreampDb !== null && rawPreampDb > PEQ_LIMITS.PRE_GAIN_MAX,
        activeBandCount: active.length,
      };
    },
    async exportApoText(bands, preGainDb) {
      await ctx.beforeRpcCall('exportApoText');
      return serializeBandsToApoText(
        [...bands].sort((a, b) => a.index - b.index),
        validatePreGain(preGainDb),
      );
    },
  };
}
