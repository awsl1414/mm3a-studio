import { describe, expect, it } from 'vitest';
import {
  BYPASS_COEFFS,
  biquadMagnitudeDb,
  cascadeMagnitudeDb,
  computeBiquadCoeffs,
  recommendedPreGainDb,
} from '../peq-math';
import type { PeqBand } from '../types';

describe('RBJ Biquad 幅频响应与防削波余量计算', () => {
  it('Peaking 滤波器在中心频率处精确达到目标增益，在远离中心频率处趋近 0 dB', () => {
    const band: PeqBand = {
      index: 0,
      freq_hz: 1000,
      q: 1.4,
      gain_db: 6.0,
      filter_type: 'Peaking',
    };
    const atCenter = cascadeMagnitudeDb([band], 1000, 48_000);
    const farLow = cascadeMagnitudeDb([band], 20, 48_000);
    const farHigh = cascadeMagnitudeDb([band], 18_000, 48_000);

    expect(Math.abs(atCenter - 6.0)).toBeLessThan(0.05);
    expect(Math.abs(farLow)).toBeLessThan(0.2);
    expect(Math.abs(farHigh)).toBeLessThan(0.3);
  });

  it('两段同频 +3.0 dB Peaking 叠加后推荐防削波余量约为 -6.0 dB（与 mm3a-protocol 一致）', () => {
    const bands: PeqBand[] = [
      { index: 0, freq_hz: 1000, q: 1.0, gain_db: 3.0, filter_type: 'Peaking' },
      { index: 1, freq_hz: 1000, q: 1.0, gain_db: 3.0, filter_type: 'Peaking' },
    ];
    const headroom = recommendedPreGainDb(bands, 48_000);
    expect(headroom).toBeLessThanOrEqual(0);
    expect(headroom).toBeGreaterThanOrEqual(-6.1);
    expect(headroom).toBeLessThanOrEqual(-5.9);
  });

  it('LowShelf / HighShelf / LowPass / HighPass 与 Off 旁路响应方向正确', () => {
    const lowShelf: PeqBand = {
      index: 0,
      freq_hz: 120,
      q: 0.71,
      gain_db: 6.0,
      filter_type: 'LowShelf',
    };
    expect(cascadeMagnitudeDb([lowShelf], 30, 48_000)).toBeGreaterThan(5.0);
    expect(Math.abs(cascadeMagnitudeDb([lowShelf], 10_000, 48_000))).toBeLessThan(0.1);

    const highPass: PeqBand = {
      index: 1,
      freq_hz: 500,
      q: Math.SQRT1_2,
      gain_db: 0,
      filter_type: 'HighPass',
    };
    expect(cascadeMagnitudeDb([highPass], 50, 48_000)).toBeLessThan(-30);
    expect(Math.abs(cascadeMagnitudeDb([highPass], 8000, 48_000))).toBeLessThan(0.1);

    const offBand: PeqBand = {
      index: 2,
      freq_hz: 1000,
      q: 1.0,
      gain_db: 12.0,
      filter_type: 'Off',
    };
    expect(computeBiquadCoeffs(offBand, 48_000)).toEqual(BYPASS_COEFFS);
    expect(biquadMagnitudeDb(BYPASS_COEFFS, 1000, 48_000)).toBe(0);
  });

  it('非法 NaN/Infinity 采样率安全退化为 0 dB 不抛错', () => {
    const band: PeqBand = {
      index: 0,
      freq_hz: 1000,
      q: 1.0,
      gain_db: 3.0,
      filter_type: 'Peaking',
    };
    expect(computeBiquadCoeffs(band, Number.NaN)).toEqual(BYPASS_COEFFS);
    expect(cascadeMagnitudeDb([band], 1000, Number.POSITIVE_INFINITY)).toBe(0);
    expect(recommendedPreGainDb([band], Number.NaN)).toBe(0);
  });
});
