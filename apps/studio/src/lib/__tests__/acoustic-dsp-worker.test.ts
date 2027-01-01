// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import { analyzeLogSweepRecording, generateLogSweep, RoomSweepError } from '../room-sweep';
import {
  type AcousticDspWorkerRequest,
  type AcousticDspWorkerResponse,
  handleAcousticDspRequest,
} from '../workers/acoustic-dsp.worker';
import {
  AcousticDspClient,
  WORKER_FR_PARSE_THRESHOLD_BYTES,
  type WorkerLike,
} from '../workers/acoustic-dsp-client';

function createInProcessMockWorker(options?: { deferDelivery?: boolean }) {
  const messageListeners = new Set<
    (event: MessageEvent<AcousticDspWorkerResponse> | ErrorEvent) => void
  >();
  const errorListeners = new Set<
    (event: MessageEvent<AcousticDspWorkerResponse> | ErrorEvent) => void
  >();
  const posted: Array<{ message: AcousticDspWorkerRequest; transfer?: Transferable[] }> = [];
  const queuedDeliveries: Array<() => void> = [];
  const terminate = vi.fn();

  const worker: WorkerLike = {
    postMessage(message, transfer) {
      posted.push({ message, transfer });
      const deliver = () => {
        const response = handleAcousticDspRequest(message);
        for (const fn of messageListeners) {
          fn({ data: response } as MessageEvent<AcousticDspWorkerResponse>);
        }
      };
      if (options?.deferDelivery) {
        queuedDeliveries.push(deliver);
      } else {
        queueMicrotask(deliver);
      }
    },
    terminate,
    addEventListener(type, listener) {
      if (type === 'message') messageListeners.add(listener);
      else errorListeners.add(listener);
    },
    removeEventListener(type, listener) {
      if (type === 'message') messageListeners.delete(listener);
      else errorListeners.delete(listener);
    },
  };

  return {
    worker,
    posted,
    queuedDeliveries,
    terminate,
    flushNext() {
      const fn = queuedDeliveries.shift();
      fn?.();
    },
    flushAll() {
      while (queuedDeliveries.length > 0) {
        queuedDeliveries.shift()?.();
      }
    },
  };
}

function buildLargeFrCsv(lineCount: number): string {
  const lines = ['# Freq(Hz), SPL(dB)'];
  for (let i = 0; i < lineCount; i++) {
    const freq = 20 * 1000 ** (i / Math.max(1, lineCount - 1));
    const spl = 60 + Math.sin(i * 0.1) * 3;
    lines.push(`${freq.toFixed(2)}, ${spl.toFixed(3)}`);
  }
  return lines.join('\n');
}

describe('acoustic-dsp Web Worker 协议、Transferable 零拷贝与取消/降级闭环', () => {
  it('通过 Transferable ArrayBuffer 零拷贝移交扫频缓冲且与同步反卷积数值一致', async () => {
    const signals = generateLogSweep({
      sampleRateHz: 48_000,
      durationSec: 0.5,
      tailSilenceSec: 0.1,
    });
    const recorded = new Float64Array(signals.sweep.length + 512);
    recorded.set(signals.sweep, 240);

    const expected = analyzeLogSweepRecording(recorded, signals, {
      minFreqHz: 40,
      maxFreqHz: 16_000,
      pointCount: 24,
    });

    const mock = createInProcessMockWorker();
    const client = new AcousticDspClient(() => mock.worker);

    const recordedCopy = Float64Array.from(recorded);
    const signalsCopy = {
      ...signals,
      sweep: Float64Array.from(signals.sweep),
      inverseFilter: Float64Array.from(signals.inverseFilter),
    };

    const result = await client.analyzeRoomSweep(recordedCopy, signalsCopy, {
      analysisOptions: { minFreqHz: 40, maxFreqHz: 16_000, pointCount: 24 },
      transferInputs: true,
    });

    expect(mock.posted).toHaveLength(1);
    expect(mock.posted[0]?.transfer).toHaveLength(3);
    expect(mock.posted[0]?.transfer).toContain(recordedCopy.buffer);
    expect(mock.posted[0]?.transfer).toContain(signalsCopy.sweep.buffer);
    expect(mock.posted[0]?.transfer).toContain(signalsCopy.inverseFilter.buffer);

    expect(result.points).toEqual(expected.points);
    expect(result.estimatedLatencyMs).toBe(expected.estimatedLatencyMs);
    expect(result.snrEstimateDb).toBe(expected.snrEstimateDb);
    client.dispose();
  });

  it('Worker 内抛出的 RoomSweepError 完整保留错误码并透传回调用端', async () => {
    const signals = generateLogSweep({
      sampleRateHz: 48_000,
      durationSec: 0.3,
      tailSilenceSec: 0.05,
    });
    const silent = new Float64Array(signals.sweep.length + 256);

    const mock = createInProcessMockWorker();
    const client = new AcousticDspClient(() => mock.worker);

    await expect(client.analyzeRoomSweep(silent, signals)).rejects.toMatchObject({
      name: 'RoomSweepError',
      code: 'signal_too_quiet',
    });
    client.dispose();
  });

  it('大 FR CSV（> 16 KB）自动卸载至 Worker，小文本同步求值，AbortSignal 精准取消过期请求', async () => {
    const mock = createInProcessMockWorker({ deferDelivery: true });
    const client = new AcousticDspClient(() => mock.worker);

    const smallCsv = '20, 55.0\n100, 60.0\n1000, 60.5\n10000, 59.0';
    expect(smallCsv.length).toBeLessThan(WORKER_FR_PARSE_THRESHOLD_BYTES);
    const smallRes = await client.parseFrequencyResponse(smallCsv);
    expect(smallRes.usedWorker).toBe(false);
    expect(smallRes.count).toBe(4);
    expect(mock.posted).toHaveLength(0);

    const largeCsv1 = buildLargeFrCsv(1_500);
    const largeCsv2 = buildLargeFrCsv(1_800);
    expect(largeCsv1.length).toBeGreaterThan(WORKER_FR_PARSE_THRESHOLD_BYTES);

    const ctrl1 = new AbortController();
    const p1 = client.parseFrequencyResponse(largeCsv1, { signal: ctrl1.signal });
    const p2 = client.parseFrequencyResponse(largeCsv2);

    expect(mock.posted).toHaveLength(2);
    expect(client.pendingCount).toBe(2);

    // 取消第一个过期解析请求，并按乱序先送达已取消请求再送达最新请求
    ctrl1.abort();
    await expect(p1).rejects.toThrow(/cancelled/i);
    expect(client.pendingCount).toBe(1);

    mock.flushAll();
    const res2 = await p2;
    expect(res2.usedWorker).toBe(true);
    expect(res2.count).toBe(1_800);
    expect(client.pendingCount).toBe(0);
    client.dispose();
  });

  it('无 Worker 环境（Node/Vitest 降级）自动回退至纯同步计算零抛错', async () => {
    const client = new AcousticDspClient(() => null);
    const largeCsv = buildLargeFrCsv(1_200);
    expect(largeCsv.length).toBeGreaterThan(WORKER_FR_PARSE_THRESHOLD_BYTES);

    const parsed = await client.parseFrequencyResponse(largeCsv);
    expect(parsed.usedWorker).toBe(false);
    expect(parsed.count).toBe(1_200);

    const signals = generateLogSweep({
      sampleRateHz: 48_000,
      durationSec: 0.35,
      tailSilenceSec: 0.05,
    });
    const recorded = new Float64Array(signals.sweep.length + 256);
    recorded.set(signals.sweep, 120);
    const sweepRes = await client.analyzeRoomSweep(recorded, signals, {
      analysisOptions: { pointCount: 16 },
    });
    expect(sweepRes.points).toHaveLength(16);

    const abortedCtrl = new AbortController();
    abortedCtrl.abort();
    await expect(
      client.analyzeRoomSweep(recorded, signals, { signal: abortedCtrl.signal }),
    ).rejects.toBeInstanceOf(RoomSweepError);
    client.dispose();
  });
});
