import { describe, expect, it } from 'vitest';
import { MockStudioTransport } from '../mock-transport';
import { cascadeMagnitudeDb } from '../peq-math';
import {
  analyzeLogSweepRecording,
  applyBiquadChainToSignal,
  generateLogSweep,
  RoomSweepError,
} from '../room-sweep';
import { DeviceStore } from '../stores/device.svelte';
import { LogsStore } from '../stores/logs.svelte';
import type { PeqBand } from '../types';

function addDelay(signal: Float64Array, delaySamples: number, tailPadding = 2_048): Float64Array {
  const out = new Float64Array(delaySamples + signal.length + tailPadding);
  out.set(signal, delaySamples);
  return out;
}

describe('房间麦克风对数扫频（Log-Sweep）反卷积精度与 AutoEQ 闭环单测', () => {
  it('平坦直通系统叠加 12 ms 声学延迟时，反卷积平坦度误差 < 0.25 dB 且延迟估计准确', () => {
    const sampleRateHz = 48_000;
    const signals = generateLogSweep({
      sampleRateHz,
      startFreqHz: 20,
      endFreqHz: 20_000,
      durationSec: 1.5,
      amplitude: 0.3,
      tailSilenceSec: 0.2,
    });
    const delayMs = 12;
    const delaySamples = Math.round((delayMs / 1_000) * sampleRateHz);
    const recorded = addDelay(signals.sweep, delaySamples);

    const result = analyzeLogSweepRecording(recorded, signals, {
      minFreqHz: 40,
      maxFreqHz: 16_000,
      pointCount: 40,
      octaveSmoothingFraction: 6,
    });

    expect(result.clippingDetected).toBe(false);
    expect(Math.abs(result.estimatedLatencyMs - delayMs)).toBeLessThan(0.5);
    expect(result.snrEstimateDb).toBeGreaterThan(45);
    expect(result.points).toHaveLength(40);

    // 相对 1 kHz 参考基准的平坦度误差应严格在 ±0.25 dB 以内
    const refPoint = result.points.reduce((best, cur) =>
      Math.abs(cur.freqHz - 1_000) < Math.abs(best.freqHz - 1_000) ? cur : best,
    );
    for (const pt of result.points) {
      const deviation = Math.abs(pt.splDb - refPoint.splDb);
      expect(deviation, `freq=${pt.freqHz} Hz deviation=${deviation.toFixed(3)} dB`).toBeLessThan(
        0.25,
      );
    }
  });

  it('合成三段房间 Biquad 滤波器反卷积恢复曲线与解析幅频响应高度吻合（RMS < 0.5 dB）', () => {
    const sampleRateHz = 48_000;
    const signals = generateLogSweep({
      sampleRateHz,
      startFreqHz: 20,
      endFreqHz: 20_000,
      durationSec: 1.8,
      amplitude: 0.2,
      tailSilenceSec: 0.25,
    });

    // 构造典型桌面近场声学缺陷：120 Hz 驻波峰 +8 dB、480 Hz 桌面反射谷 -5 dB、4.5 kHz 高频架 +4 dB
    const syntheticRoom: PeqBand[] = [
      { index: 0, freq_hz: 120, q: 2.5, gain_db: 8.0, filter_type: 'Peaking' },
      { index: 1, freq_hz: 480, q: 2.0, gain_db: -5.0, filter_type: 'Peaking' },
      { index: 2, freq_hz: 4_500, q: 0.71, gain_db: 4.0, filter_type: 'HighShelf' },
    ];

    const filtered = applyBiquadChainToSignal(signals.sweep, syntheticRoom, sampleRateHz);
    const delaySamples = Math.round(0.008 * sampleRateHz); // 8 ms 传播延迟
    const recorded = addDelay(filtered, delaySamples, 4_096);

    const result = analyzeLogSweepRecording(recorded, signals, {
      minFreqHz: 40,
      maxFreqHz: 16_000,
      pointCount: 48,
      octaveSmoothingFraction: 12,
      postPeakWindowMs: 80,
    });

    expect(result.clippingDetected).toBe(false);
    expect(Math.abs(result.estimatedLatencyMs - 8)).toBeLessThan(0.5);

    // 对齐 1 kHz 处的绝对偏移后逐点对比解析 cascadeMagnitudeDb
    const refIdx = result.points.reduce(
      (bestIdx, cur, idx, arr) =>
        Math.abs(cur.freqHz - 1_000) < Math.abs(arr[bestIdx].freqHz - 1_000) ? idx : bestIdx,
      0,
    );
    const refOffset =
      result.points[refIdx].splDb -
      cascadeMagnitudeDb(syntheticRoom, result.points[refIdx].freqHz, sampleRateHz);

    let sumSqErr = 0;
    let maxErr = 0;
    for (const pt of result.points) {
      const expectedDb = cascadeMagnitudeDb(syntheticRoom, pt.freqHz, sampleRateHz);
      const recoveredDb = pt.splDb - refOffset;
      const err = Math.abs(recoveredDb - expectedDb);
      sumSqErr += err * err;
      if (err > maxErr) maxErr = err;
    }
    const rmsErr = Math.sqrt(sumSqErr / result.points.length);

    expect(rmsErr).toBeLessThan(0.5);
    expect(maxErr).toBeLessThan(1.0);
  });

  it('扫频输出 CSV 无缝串联 AutoEQ 求解器闭环，压低低频驻波并维持 <= 0 dB 安全余量', async () => {
    const sampleRateHz = 48_000;
    const signals = generateLogSweep({
      sampleRateHz,
      startFreqHz: 20,
      endFreqHz: 20_000,
      durationSec: 1.2,
      amplitude: 0.2,
      tailSilenceSec: 0.2,
    });
    const boomRoom: PeqBand[] = [
      { index: 0, freq_hz: 125, q: 1.8, gain_db: 7.5, filter_type: 'Peaking' },
    ];
    const recorded = addDelay(
      applyBiquadChainToSignal(signals.sweep, boomRoom, sampleRateHz),
      240,
      2_048,
    );
    const sweepResult = analyzeLogSweepRecording(recorded, signals, {
      minFreqHz: 30,
      maxFreqHz: 16_000,
      pointCount: 36,
      octaveSmoothingFraction: 6,
    });

    const store = new DeviceStore({
      transport: new MockStudioTransport('V2Full'),
      logs: new LogsStore(),
    });
    await store.init();

    const solution = await store.solveAutoEq({
      measurementText: sweepResult.csvText,
      targetCurve: 'monitor',
      maxBoostDb: 6.0,
      sampleRateHz,
    });
    expect(solution).not.toBeNull();
    expect(solution?.bands).toHaveLength(8);
    expect(solution?.recommendedPreGainDb).toBeLessThanOrEqual(0);
    expect(solution?.rmsErrorAfterDb).toBeLessThan(solution?.rmsErrorBeforeDb ?? 0);

    // 125 Hz 槽位（index=1）应给出负向衰减以抑制 125 Hz 房间驻波峰
    const band125 = solution?.bands.find((b) => b.freq_hz === 125);
    expect(band125?.gain_db ?? 0).toBeLessThan(-2.0);
  });

  it('静音输入与过短缓冲被显式拒绝，输入削波被准确标记', () => {
    const signals = generateLogSweep({
      sampleRateHz: 48_000,
      durationSec: 0.4,
      tailSilenceSec: 0.1,
    });

    // 过短录音
    expect(() => analyzeLogSweepRecording(new Float64Array(100), signals)).toThrow(RoomSweepError);

    // 静音录音
    const silent = new Float64Array(signals.sweep.length + 1_024);
    try {
      analyzeLogSweepRecording(silent, signals);
      expect.unreachable('静音录音应抛出 signal_too_quiet');
    } catch (err) {
      expect(err).toBeInstanceOf(RoomSweepError);
      expect((err as RoomSweepError).code).toBe('signal_too_quiet');
    }

    // 过载削波录音
    const clipped = Float64Array.from(signals.sweep, (v) => Math.max(-1, Math.min(1, v * 8)));
    const result = analyzeLogSweepRecording(addDelay(clipped, 64), signals);
    expect(result.clippingDetected).toBe(true);
    expect(result.peakInputDbfs).toBeGreaterThan(-0.5);
  });
});
