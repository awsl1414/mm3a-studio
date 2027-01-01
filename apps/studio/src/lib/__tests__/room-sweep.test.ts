import { afterEach, describe, expect, it, vi } from 'vitest';
import { MockStudioTransport } from '../mock-transport';
import { cascadeMagnitudeDb } from '../peq-math';
import {
  analyzeLogSweepRecording,
  applyBiquadChainToSignal,
  captureRoomLogSweep,
  generateLogSweep,
  RoomSweepError,
} from '../room-sweep';
import { DeviceStore } from '../stores/device.svelte';
import { LogsStore } from '../stores/logs.svelte';
import type { PeqBand } from '../types';
import { acousticDspClient } from '../workers/acoustic-dsp-client';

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

interface MockWebAudioHarness {
  trackStop: ReturnType<typeof vi.fn>;
  micDisconnect: ReturnType<typeof vi.fn>;
  workletDisconnect: ReturnType<typeof vi.fn>;
  sourceDisconnect: ReturnType<typeof vi.fn>;
  sourceStart: ReturnType<typeof vi.fn>;
  sourceStop: ReturnType<typeof vi.fn>;
  ctxClose: ReturnType<typeof vi.fn>;
  getUserMedia: ReturnType<typeof vi.fn>;
  addModule: ReturnType<typeof vi.fn>;
  lastSource: { onended: (() => void) | null } | null;
}

function installWebAudioMock(options?: {
  getUserMediaImpl?: () => Promise<MediaStream>;
  audioContextCtorError?: Error;
  addModuleImpl?: () => Promise<void>;
  autoEndPlayback?: boolean;
}): MockWebAudioHarness {
  const trackStop = vi.fn();
  const micDisconnect = vi.fn();
  const workletDisconnect = vi.fn();
  const sourceDisconnect = vi.fn();
  const sourceStart = vi.fn();
  const sourceStop = vi.fn();
  const ctxClose = vi.fn().mockResolvedValue(undefined);
  const addModule = vi.fn(options?.addModuleImpl ?? (async () => {}));
  const stream = { getTracks: () => [{ stop: trackStop }] } as unknown as MediaStream;
  const getUserMedia = vi.fn(options?.getUserMediaImpl ?? (async () => stream));

  const harness: MockWebAudioHarness = {
    trackStop,
    micDisconnect,
    workletDisconnect,
    sourceDisconnect,
    sourceStart,
    sourceStop,
    ctxClose,
    getUserMedia,
    addModule,
    lastSource: null,
  };

  Object.defineProperty(navigator, 'mediaDevices', {
    configurable: true,
    value: { getUserMedia },
  });

  class FakeAudioContext {
    sampleRate = 48_000;
    state = 'running';
    destination = {};
    onstatechange: (() => void) | null = null;
    audioWorklet = { addModule };
    constructor() {
      if (options?.audioContextCtorError) {
        throw options.audioContextCtorError;
      }
    }
    resume = vi.fn().mockResolvedValue(undefined);
    close = vi.fn(async () => {
      this.state = 'closed';
      await ctxClose();
    });
    createMediaStreamSource = vi.fn(() => ({
      connect: vi.fn(),
      disconnect: micDisconnect,
    }));
    createBuffer = vi.fn((_ch: number, len: number) => ({
      length: len,
      copyToChannel: vi.fn(),
    }));
    createBufferSource = vi.fn(() => {
      const node = {
        buffer: null,
        onended: null as (() => void) | null,
        connect: vi.fn(),
        disconnect: sourceDisconnect,
        start: () => {
          sourceStart();
          if (options?.autoEndPlayback) {
            queueMicrotask(() => node.onended?.());
          }
        },
        stop: sourceStop,
      };
      harness.lastSource = node;
      return node;
    });
  }

  class FakeAudioWorkletNode {
    port = {
      onmessage: null as ((e: MessageEvent<ArrayBuffer>) => void) | null,
      postMessage: vi.fn(),
    };
    disconnect = workletDisconnect;
  }

  vi.stubGlobal('AudioContext', FakeAudioContext);
  vi.stubGlobal('AudioWorkletNode', FakeAudioWorkletNode);
  return harness;
}

describe('captureRoomLogSweep Web Audio 生命周期与异常释放测试', () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('入口 signal.aborted === true 时直接抛 sweep_aborted 且不调用 getUserMedia', async () => {
    const h = installWebAudioMock();
    const ctrl = new AbortController();
    ctrl.abort();

    await expect(captureRoomLogSweep({ signal: ctrl.signal })).rejects.toMatchObject({
      code: 'sweep_aborted',
    });
    expect(h.getUserMedia).not.toHaveBeenCalled();
  });

  it('getUserMedia 成功但 new AudioContext 抛错时必须执行 track.stop() 零泄漏', async () => {
    const h = installWebAudioMock({ audioContextCtorError: new Error('device busy') });

    await expect(captureRoomLogSweep()).rejects.toThrow('device busy');
    expect(h.trackStop).toHaveBeenCalledTimes(1);
    expect(h.ctxClose).not.toHaveBeenCalled();
  });

  it('addModule 期间触发 abort() 绝不调用 sourceNode.start() 且完整释放所有资源', async () => {
    const ctrl = new AbortController();
    const h = installWebAudioMock({
      addModuleImpl: async () => {
        ctrl.abort();
      },
    });

    await expect(captureRoomLogSweep({ signal: ctrl.signal })).rejects.toMatchObject({
      code: 'sweep_aborted',
    });
    expect(h.sourceStart).not.toHaveBeenCalled();
    expect(h.trackStop).toHaveBeenCalledTimes(1);
    expect(h.ctxClose).toHaveBeenCalledTimes(1);
  });

  it('getUserMedia 期间触发 abort() 绝不创建 AudioContext 或播扫频且释放麦克风轨', async () => {
    const ctrl = new AbortController();
    const trackStop = vi.fn();
    const stream = { getTracks: () => [{ stop: trackStop }] } as unknown as MediaStream;
    const h = installWebAudioMock({
      getUserMediaImpl: async () => {
        ctrl.abort();
        return stream;
      },
    });

    await expect(captureRoomLogSweep({ signal: ctrl.signal })).rejects.toMatchObject({
      code: 'sweep_aborted',
    });
    expect(h.sourceStart).not.toHaveBeenCalled();
    expect(trackStop).toHaveBeenCalledTimes(1);
    expect(h.ctxClose).not.toHaveBeenCalled();
  });

  it('麦克风拒权时精确抛 mic_permission_denied 且零资源泄漏', async () => {
    const h = installWebAudioMock({
      getUserMediaImpl: async () => {
        throw new Error('Permission denied');
      },
    });

    await expect(captureRoomLogSweep()).rejects.toMatchObject({
      code: 'mic_permission_denied',
    });
    expect(h.trackStop).not.toHaveBeenCalled();
    expect(h.ctxClose).not.toHaveBeenCalled();
  });

  it('onended 永不触发时硬超时兜底退出并清理全部资源', async () => {
    vi.useFakeTimers();
    const h = installWebAudioMock({ autoEndPlayback: false });
    const promise = captureRoomLogSweep({
      sweepConfig: { durationSec: 0.2, tailSilenceSec: 0.05 },
    });
    const assertion = expect(promise).rejects.toMatchObject({
      code: 'invalid_recording',
    });

    await vi.advanceTimersByTimeAsync(3_500);
    await assertion;
    expect(h.sourceStart).toHaveBeenCalledTimes(1);
    expect(h.micDisconnect).toHaveBeenCalledTimes(1);
    expect(h.workletDisconnect).toHaveBeenCalledTimes(1);
    expect(h.sourceDisconnect).toHaveBeenCalledTimes(1);
    expect(h.trackStop).toHaveBeenCalledTimes(1);
    expect(h.ctxClose).toHaveBeenCalledTimes(1);
  });

  it('连续两轮扫频（第 1 轮取消 -> 第 2 轮成功）无残留状态且资源全部释放', async () => {
    const ctrl1 = new AbortController();
    const h1 = installWebAudioMock({
      addModuleImpl: async () => {
        ctrl1.abort();
      },
    });
    await expect(captureRoomLogSweep({ signal: ctrl1.signal })).rejects.toMatchObject({
      code: 'sweep_aborted',
    });
    expect(h1.trackStop).toHaveBeenCalledTimes(1);
    expect(h1.ctxClose).toHaveBeenCalledTimes(1);

    const h2 = installWebAudioMock({ autoEndPlayback: true });
    vi.spyOn(acousticDspClient, 'analyzeRoomSweep').mockResolvedValue({
      points: [{ freqHz: 100, splDb: 80 }],
      csvText: '100, 80',
      peakInputDbfs: -6,
      clippingDetected: false,
      estimatedLatencyMs: 5,
      snrEstimateDb: 50,
      sampleRateHz: 48_000,
    });

    const res = await captureRoomLogSweep({
      sweepConfig: { durationSec: 0.1, tailSilenceSec: 0.05 },
    });
    expect(res.points).toHaveLength(1);
    expect(h2.micDisconnect).toHaveBeenCalledTimes(1);
    expect(h2.workletDisconnect).toHaveBeenCalledTimes(1);
    expect(h2.sourceDisconnect).toHaveBeenCalledTimes(1);
    expect(h2.trackStop).toHaveBeenCalledTimes(1);
    expect(h2.ctxClose).toHaveBeenCalledTimes(1);
  });
});
