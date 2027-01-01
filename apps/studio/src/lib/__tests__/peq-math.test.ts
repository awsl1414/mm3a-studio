// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { createFlatPeqBands, MM3A_BASELINE_FR_POINTS, PEQ_LIMITS } from '../constants';
import {
  evaluateVolumeAdaptationAdvice,
  getMm3aPresetById,
  MM3A_CURATED_PRESETS,
  MM3A_PRESET_CATEGORIES,
} from '../mm3a-peq-presets';
import {
  analyzeHeadroom,
  analyzeSubBassBoostDb,
  BYPASS_COEFFS,
  biquadMagnitudeDb,
  biquadMagnitudeDbFromTrig,
  cascadeMagnitudeDb,
  computeBiquadCoeffs,
  evaluateWorkbenchCurves,
  getLogFreqTrigLut,
  interpolateFrCurveDb,
  isValidPeqBand,
  PeqBandDeltaCache,
  recommendedPreGainDb,
  sampleMiniSparkline,
  sortBandsByFrequency,
} from '../peq-math';
import type { PeqBand, WorkspacePeqBand } from '../types';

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

  it('analyzeHeadroom 精准识别 0 dBFS 削波并给出应用后零削波的建议 PRE_GAIN', () => {
    const bands: PeqBand[] = [
      { index: 0, freq_hz: 2_400, q: 1.5, gain_db: 3.15, filter_type: 'Peaking' },
    ];
    const clipping = analyzeHeadroom(bands, -1.0, 48_000);
    expect(clipping.peakBoostDb).toBeCloseTo(3.15, 1);
    expect(Math.abs(clipping.peakFreqHz - 2_400)).toBeLessThan(120);
    expect(clipping.netPeakDb).toBeGreaterThan(2.0);
    expect(clipping.isClipping).toBe(true);
    expect(clipping.suggestedPreGainDb).toBeLessThanOrEqual(-3.1);

    const safe = analyzeHeadroom(bands, clipping.suggestedPreGainDb, 48_000);
    expect(safe.isClipping).toBe(false);
    expect(safe.netPeakDb).toBeLessThanOrEqual(0.05);

    const cutOnly: PeqBand[] = [
      { index: 0, freq_hz: 160, q: 2.0, gain_db: -3.5, filter_type: 'Peaking' },
    ];
    const cutHeadroom = analyzeHeadroom(cutOnly, 0, 48_000);
    expect(cutHeadroom.peakBoostDb).toBe(0);
    expect(cutHeadroom.suggestedPreGainDb).toBe(0);
    expect(cutHeadroom.isClipping).toBe(false);
  });

  it('analyzeSubBassBoostDb 精确测量 20–80 Hz 级联净增益并区分高通抵消', () => {
    const pureLowShelf: PeqBand[] = [
      { index: 0, freq_hz: 62, q: 0.71, gain_db: 4.0, filter_type: 'LowShelf' },
    ];
    expect(analyzeSubBassBoostDb(pureLowShelf, 48_000)).toBeGreaterThan(3.5);

    // HP 44 Hz 与 LS 56 Hz +3.5 dB 级联后 20–80 Hz 净增益受高通压制
    const controlledSub: PeqBand[] = [
      { index: 0, freq_hz: 44, q: 0.71, gain_db: 0.0, filter_type: 'HighPass' },
      { index: 1, freq_hz: 56, q: 0.75, gain_db: 3.5, filter_type: 'LowShelf' },
    ];
    expect(analyzeSubBassBoostDb(controlledSub, 48_000)).toBeLessThan(1.0);

    // 高频增益不影响 20–80 Hz 区间
    const trebleOnly: PeqBand[] = [
      { index: 0, freq_hz: 8_000, q: 1.0, gain_db: 6.0, filter_type: 'HighShelf' },
    ];
    expect(analyzeSubBassBoostDb(trebleOnly, 48_000)).toBeLessThan(0.05);
  });

  it('sortBandsByFrequency 与 isValidPeqBand 正确排序并校验硬件边界', () => {
    const bands: WorkspacePeqBand[] = [
      {
        id: 'b0',
        index: 0,
        freq_hz: 6_000,
        q: 1.2,
        gain_db: 1.0,
        filter_type: 'Peaking',
        enabled: true,
      },
      { id: 'b1', index: 1, freq_hz: 80, q: 1.0, gain_db: 0.0, filter_type: 'Off', enabled: false },
      {
        id: 'b2',
        index: 2,
        freq_hz: 160,
        q: 2.0,
        gain_db: -3.0,
        filter_type: 'Peaking',
        enabled: true,
      },
      {
        id: 'b3',
        index: 3,
        freq_hz: 500,
        q: 1.4,
        gain_db: 2.0,
        filter_type: 'Peaking',
        enabled: false,
      },
    ];
    const sorted = sortBandsByFrequency(bands);
    expect(sorted.map((b) => b.id)).toEqual(['b2', 'b0', 'b1', 'b3']);
    expect(sorted.map((b) => b.index)).toEqual([0, 1, 2, 3]);

    expect(isValidPeqBand(bands[0])).toBe(true);
    expect(isValidPeqBand({ ...bands[0], freq_hz: 10 })).toBe(false);
    expect(isValidPeqBand({ ...bands[0], q: 12 })).toBe(false);
    expect(isValidPeqBand({ ...bands[0], gain_db: 15 })).toBe(false);
  });
});

describe('MM3A 官方基准频响校准与 13 套声学预设唯一真相源', () => {
  it('MM3A_BASELINE_FR_POINTS 精确对齐官方实测滚降特征（-3 dB @ 60.29 Hz, 145..20k ≈ 60.0 dB）', () => {
    expect(MM3A_BASELINE_FR_POINTS).toHaveLength(48);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 20)).toBeCloseTo(25.6, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 40)).toBeCloseTo(47.3, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 43.78)).toBeCloseTo(50.0, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 50)).toBeCloseTo(53.5, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 51.22)).toBeCloseTo(54.0, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 60)).toBeCloseTo(56.9, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 60.29)).toBeCloseTo(57.0, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 145)).toBeCloseTo(60.0, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 1_000)).toBeCloseTo(60.0, 1);
    expect(interpolateFrCurveDb(MM3A_BASELINE_FR_POINTS, 20_000)).toBeCloseTo(60.0, 1);
  });

  it('全部 13 套预设锁定 ID、规范化 8 段、参数合法且 48 kHz RBJ 级联严格零削波', () => {
    const expectedIds = [
      'mm3a_desktop_minimal_2b',
      'mm3a_near_wall_3b',
      'mm3a_driver_safe_balance_4b',
      'mm3a_warm_studio_5b',
      'mm3a_controlled_sub_6b',
      'mm3a_vocal_podcast_6b',
      'mm3a_cinema_dialogue_6b',
      'mm3a_late_night_loudness_6b',
      'mm3a_fps_imaging_7b',
      'mm3a_vdsf_reference_8b',
      'mm3a_high_spl_guard_6b',
      'mm3a_high_spl_max_clean_7b',
      'mm3a_low_vol_precision_6b',
    ];
    expect(MM3A_CURATED_PRESETS).toHaveLength(13);
    expect(MM3A_CURATED_PRESETS.map((p) => p.id)).toEqual(expectedIds);

    for (const preset of MM3A_CURATED_PRESETS) {
      expect(getMm3aPresetById(preset.id)).toBe(preset);
      expect(MM3A_PRESET_CATEGORIES).toContain(preset.category);
      expect(preset.bands).toHaveLength(PEQ_LIMITS.BAND_COUNT);
      expect(preset.bands.map((b) => b.index)).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
      expect(preset.preGainDb).toBeLessThanOrEqual(0.0);
      expect(preset.preGainDb).toBeGreaterThanOrEqual(PEQ_LIMITS.PRE_GAIN_MIN);

      // 勘误 E-20：全部 13 套预设在段 0..7 绝不含 FilterType::Off；
      // 未用尾槽使用三轨恒等直通 Peaking (1000 Hz / Q 0.75 / 0 dB)。
      expect(preset.bands.filter((b) => b.filter_type === 'Off')).toHaveLength(0);
      const activeBands = preset.bands.slice(0, preset.activeBandCount);
      const inactiveBands = preset.bands.slice(preset.activeBandCount);
      expect(activeBands).toHaveLength(preset.activeBandCount);
      expect(preset.activeBandCount).toBeGreaterThanOrEqual(2);
      expect(preset.activeBandCount).toBeLessThanOrEqual(8);

      for (const band of preset.bands) {
        expect(isValidPeqBand(band)).toBe(true);
      }
      for (const bypassBand of inactiveBands) {
        expect(bypassBand.filter_type).toBe('Peaking');
        expect(bypassBand.freq_hz).toBe(1_000);
        expect(bypassBand.gain_db).toBe(0);
        expect(bypassBand.q).toBe(0.75);
      }

      const headroom = analyzeHeadroom(preset.bands, preset.preGainDb, 48_000);
      expect(headroom.isClipping).toBe(false);
      expect(headroom.netPeakDb).toBeLessThanOrEqual(0.01);
    }
    expect(getMm3aPresetById('non_existent_preset')).toBeUndefined();
  });

  it('evaluateVolumeAdaptationAdvice 按音量档位与频响特征返回精确适配建议', () => {
    const lateNight = getMm3aPresetById('mm3a_late_night_loudness_6b');
    const cinema = getMm3aPresetById('mm3a_cinema_dialogue_6b');
    const controlledSub = getMm3aPresetById('mm3a_controlled_sub_6b');
    const highSpl = getMm3aPresetById('mm3a_high_spl_guard_6b');
    const desktopMin = getMm3aPresetById('mm3a_desktop_minimal_2b');
    expect(lateNight && cinema && controlledSub && highSpl && desktopMin).toBeTruthy();

    // 高音量 (>=13) 且 20–80 Hz 净增 > 2 dB -> suggest_high_spl
    if (lateNight && cinema && controlledSub && highSpl && desktopMin) {
      expect(evaluateVolumeAdaptationAdvice(13, lateNight.bands, lateNight.preGainDb)).toBe(
        'suggest_high_spl',
      );
      expect(evaluateVolumeAdaptationAdvice(15, cinema.bands, cinema.preGainDb)).toBe(
        'suggest_high_spl',
      );
      // HP 保护后的低频预设与高声压预设不触发高音量告警
      expect(evaluateVolumeAdaptationAdvice(15, controlledSub.bands, controlledSub.preGainDb)).toBe(
        'none',
      );
      expect(evaluateVolumeAdaptationAdvice(16, highSpl.bands, highSpl.preGainDb)).toBe('none');

      // 低音量 (<=8) 且全频基本平直 -> suggest_low_vol
      expect(evaluateVolumeAdaptationAdvice(6, createFlatPeqBands(), 0)).toBe('suggest_low_vol');
      expect(evaluateVolumeAdaptationAdvice(8, createFlatPeqBands(), 0)).toBe('suggest_low_vol');
      // 已有明显调音时不重复建议低音量补偿
      expect(evaluateVolumeAdaptationAdvice(6, desktopMin.bands, desktopMin.preGainDb)).toBe(
        'none',
      );
      // 中等音量区返回 none
      expect(evaluateVolumeAdaptationAdvice(10, createFlatPeqBands(), 0)).toBe('none');
      expect(evaluateVolumeAdaptationAdvice(10, lateNight.bands, lateNight.preGainDb)).toBe('none');

      // 100 档精细模式按比例（>=80% 高声压 / <=50% 低音量）判定，绝不误把 14/100 当成高音量
      expect(
        evaluateVolumeAdaptationAdvice(14, lateNight.bands, lateNight.preGainDb, 48_000, 100),
      ).toBe('none');
      expect(evaluateVolumeAdaptationAdvice(14, createFlatPeqBands(), 0, 48_000, 100)).toBe(
        'suggest_low_vol',
      );
      expect(evaluateVolumeAdaptationAdvice(50, createFlatPeqBands(), 0, 48_000, 100)).toBe(
        'suggest_low_vol',
      );
      expect(evaluateVolumeAdaptationAdvice(51, createFlatPeqBands(), 0, 48_000, 100)).toBe('none');
      expect(
        evaluateVolumeAdaptationAdvice(79, lateNight.bands, lateNight.preGainDb, 48_000, 100),
      ).toBe('none');
      expect(
        evaluateVolumeAdaptationAdvice(80, lateNight.bands, lateNight.preGainDb, 48_000, 100),
      ).toBe('suggest_high_spl');
    }
  });

  it('sampleMiniSparkline 对相同参数签名命中模块级记忆化缓存，变更参数后精确重算', () => {
    const preset = MM3A_CURATED_PRESETS[0];
    const first = sampleMiniSparkline(preset.bands, 48_000, 48);
    const second = sampleMiniSparkline(
      preset.bands.map((b) => ({ ...b })),
      48_000,
      48,
    );
    expect(second).toBe(first);

    const differentRate = sampleMiniSparkline(preset.bands, 96_000, 48);
    expect(differentRate).not.toBe(first);
    expect(differentRate.points).toHaveLength(48);
  });
});

describe('三角查表 LUT 与 18 段 PEQ 单段增量求值缓存（PeqBandDeltaCache）', () => {
  function make18Bands(): WorkspacePeqBand[] {
    const freqs = [
      25, 40, 63, 100, 160, 250, 400, 630, 1_000, 1_600, 2_500, 3_200, 4_000, 5_600, 8_000, 10_000,
      12_500, 16_000,
    ];
    return freqs.map((freq, idx) => ({
      id: `b-${idx}`,
      index: idx,
      freq_hz: freq,
      q: 1.2 + (idx % 4) * 0.35,
      gain_db: idx % 2 === 0 ? 2.5 - idx * 0.1 : -1.8 + idx * 0.08,
      filter_type: idx === 0 ? 'LowShelf' : idx === 17 ? 'HighShelf' : 'Peaking',
      enabled: true,
    }));
  }

  it('getLogFreqTrigLut 复用缓存且与直接三角计算严格一致', () => {
    const lutA = getLogFreqTrigLut(20, 20_000, 196, 48_000);
    const lutB = getLogFreqTrigLut(20, 20_000, 196, 48_000);
    expect(lutB).toBe(lutA);
    expect(lutA.freqsHz).toHaveLength(196);

    const coeffs = computeBiquadCoeffs(
      { index: 0, freq_hz: 1_000, q: 1.4, gain_db: 4.5, filter_type: 'Peaking' },
      48_000,
    );
    for (let i = 0; i < lutA.freqsHz.length; i += 19) {
      const viaLut = biquadMagnitudeDbFromTrig(
        coeffs,
        lutA.cosW[i],
        lutA.sinW[i],
        lutA.cos2W[i],
        lutA.sin2W[i],
      );
      const direct = biquadMagnitudeDb(coeffs, lutA.freqsHz[i], 48_000);
      expect(Math.abs(viaLut - direct)).toBeLessThan(1e-12);
    }
  });

  it('拖拽 18 段中的单段仅重算 1 段（94% 减算）且与全量计算误差严格 < 1e-9 dB', () => {
    const cache = new PeqBandDeltaCache();
    let bands = make18Bands();

    const full0 = evaluateWorkbenchCurves({
      bands,
      originalFrPoints: MM3A_BASELINE_FR_POINTS,
      selectedBandIndex: 7,
      sampleRateHz: 48_000,
      sampleCount: 196,
      normalizeMode: 'absolute',
      normalizeDb: 60,
      normalizeHz: 500,
    });
    const inc0 = evaluateWorkbenchCurves({
      bands,
      originalFrPoints: MM3A_BASELINE_FR_POINTS,
      selectedBandIndex: 7,
      sampleRateHz: 48_000,
      sampleCount: 196,
      normalizeMode: 'absolute',
      normalizeDb: 60,
      normalizeHz: 500,
      deltaCache: cache,
    });
    expect(cache.lastRecomputedBandCount).toBe(18);
    for (let i = 0; i < 196; i++) {
      expect(Math.abs(inc0.peqDb[i] - full0.peqDb[i])).toBeLessThan(1e-9);
      expect(Math.abs(inc0.equalizedDb[i] - full0.equalizedDb[i])).toBeLessThan(1e-9);
      expect(
        Math.abs((inc0.selectedBandDb?.[i] ?? 0) - (full0.selectedBandDb?.[i] ?? 0)),
      ).toBeLessThan(1e-9);
    }

    // 连续 160 帧仅拖拽第 7 段（跨越定期重累加阈值 128，验证无浮点累积漂移）
    for (let frame = 1; frame <= 160; frame++) {
      bands = bands.map((b, idx) =>
        idx === 7
          ? {
              ...b,
              freq_hz: 500 + frame * 12,
              gain_db: -6 + (frame % 25) * 0.5,
              q: 0.7 + (frame % 10) * 0.2,
            }
          : b,
      );
      const inc = evaluateWorkbenchCurves({
        bands,
        originalFrPoints: MM3A_BASELINE_FR_POINTS,
        selectedBandIndex: 7,
        sampleRateHz: 48_000,
        sampleCount: 196,
        normalizeMode: 'absolute',
        normalizeDb: 60,
        normalizeHz: 500,
        deltaCache: cache,
      });
      expect(cache.lastRecomputedBandCount).toBe(1);

      if (frame === 1 || frame === 64 || frame === 128 || frame === 160) {
        const full = evaluateWorkbenchCurves({
          bands,
          originalFrPoints: MM3A_BASELINE_FR_POINTS,
          selectedBandIndex: 7,
          sampleRateHz: 48_000,
          sampleCount: 196,
          normalizeMode: 'absolute',
          normalizeDb: 60,
          normalizeHz: 500,
        });
        for (let i = 0; i < 196; i++) {
          expect(Math.abs(inc.peqDb[i] - full.peqDb[i])).toBeLessThan(1e-9);
          expect(Math.abs(inc.equalizedDb[i] - full.equalizedDb[i])).toBeLessThan(1e-9);
          expect(
            Math.abs((inc.selectedBandDb?.[i] ?? 0) - (full.selectedBandDb?.[i] ?? 0)),
          ).toBeLessThan(1e-9);
        }
      }
    }

    // 禁用该段与重新启用同样仅重算 1 段且结果与全量一致
    bands = bands.map((b, idx) => (idx === 7 ? { ...b, enabled: false } : b));
    const incDisabled = evaluateWorkbenchCurves({
      bands,
      originalFrPoints: MM3A_BASELINE_FR_POINTS,
      selectedBandIndex: 7,
      sampleRateHz: 48_000,
      sampleCount: 196,
      normalizeMode: 'relative',
      normalizeDb: 60,
      normalizeHz: 500,
      deltaCache: cache,
    });
    expect(cache.lastRecomputedBandCount).toBe(1);
    const fullDisabled = evaluateWorkbenchCurves({
      bands,
      originalFrPoints: MM3A_BASELINE_FR_POINTS,
      selectedBandIndex: 7,
      sampleRateHz: 48_000,
      sampleCount: 196,
      normalizeMode: 'relative',
      normalizeDb: 60,
      normalizeHz: 500,
    });
    for (let i = 0; i < 196; i++) {
      expect(Math.abs(incDisabled.peqDb[i] - fullDisabled.peqDb[i])).toBeLessThan(1e-9);
      expect(incDisabled.selectedBandDb?.[i]).toBe(0);
    }
  });
});
