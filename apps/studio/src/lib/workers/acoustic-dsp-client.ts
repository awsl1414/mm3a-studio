/**
 * 声学 Web Worker 客户端：
 * - 通过 Transferable ArrayBuffer 零拷贝卸载 512K 点扫频 FFT 反卷积；
 * - 对 > 16 KB 的 FR CSV 文本自动卸载至 Worker 解析，小文本直接同步求值避免跨线程开销；
 * - 支持按 `requestId` 与 `AbortSignal` 精准取消过期请求；
 * - 仅在无 `Worker` 能力的 Node/Vitest 环境中退回同步计算。
 */

import { parseFrequencyResponseText } from '../peq-math';
import {
  analyzeLogSweepRecording,
  type LogSweepSignals,
  type RoomSweepAnalysisResult,
  RoomSweepError,
  type SweepAnalysisOptions,
} from '../room-sweep';
import type { FrPointDto } from '../types';
import type { AcousticDspWorkerRequest, AcousticDspWorkerResponse } from './acoustic-dsp.worker';

/** 超过 16 KB 的 FR CSV / APO 测量文本自动路由至 Web Worker 避免主线程卡顿。 */
export const WORKER_FR_PARSE_THRESHOLD_BYTES = 16 * 1024;

export interface WorkerLike {
  postMessage: (message: AcousticDspWorkerRequest, transfer?: Transferable[]) => void;
  terminate: () => void;
  addEventListener: (
    type: 'message' | 'error' | 'messageerror',
    listener: (event: MessageEvent<AcousticDspWorkerResponse> | ErrorEvent) => void,
  ) => void;
  removeEventListener: (
    type: 'message' | 'error' | 'messageerror',
    listener: (event: MessageEvent<AcousticDspWorkerResponse> | ErrorEvent) => void,
  ) => void;
}

export type WorkerFactory = () => WorkerLike | null;

interface PendingRequest<T = unknown> {
  resolve: (value: T) => void;
  reject: (reason: unknown) => void;
  cleanupAbort?: () => void;
}

function createDefaultAcousticWorker(): WorkerLike | null {
  if (typeof Worker === 'undefined') {
    return null;
  }
  try {
    return new Worker(new URL('./acoustic-dsp.worker.ts', import.meta.url), {
      type: 'module',
    }) as unknown as WorkerLike;
  } catch {
    return null;
  }
}

function createAbortError(forSweep: boolean): Error {
  if (forSweep) {
    return new RoomSweepError('sweep_aborted', 'Room sweep analysis cancelled by user.');
  }
  const err = new Error('Acoustic DSP request cancelled.');
  err.name = 'AbortError';
  return err;
}

export interface AnalyzeSweepAsyncOptions {
  analysisOptions?: SweepAnalysisOptions;
  signal?: AbortSignal;
  /** 为 true 时直接移交输入 TypedArray 底层 ArrayBuffer（零拷贝，调用方不得再访问原缓冲）。 */
  transferInputs?: boolean;
}

export interface ParseFrAsyncOptions {
  signal?: AbortSignal;
  /** 强制走 Worker 路径（仅测试用途）。 */
  forceWorker?: boolean;
}

export interface ParseFrAsyncResult {
  points: FrPointDto[];
  count: number;
  usedWorker: boolean;
}

export class AcousticDspClient {
  private static readonly MAX_CONSECUTIVE_WORKER_ERRORS = 3;
  private readonly factory: WorkerFactory;
  private worker: WorkerLike | null = null;
  private consecutiveWorkerErrors = 0;
  private nextRequestId = 1;
  private readonly pending = new Map<number, PendingRequest>();

  private readonly handleMessage = (
    event: MessageEvent<AcousticDspWorkerResponse> | ErrorEvent,
  ): void => {
    const data = (event as MessageEvent<AcousticDspWorkerResponse>).data;
    if (!data || typeof data.requestId !== 'number') return;
    this.consecutiveWorkerErrors = 0;
    const entry = this.pending.get(data.requestId);
    if (!entry) return;

    this.pending.delete(data.requestId);
    entry.cleanupAbort?.();

    if (data.type === 'error') {
      if (data.errorCode) {
        entry.reject(new RoomSweepError(data.errorCode, data.message));
      } else {
        entry.reject(new Error(data.message));
      }
      return;
    }

    if (data.type === 'analyze_room_sweep_result') {
      entry.resolve(data.result);
      return;
    }

    entry.resolve({
      points: data.points,
      count: data.count,
      usedWorker: true,
    } satisfies ParseFrAsyncResult);
  };

  private readonly handleError = (
    event: MessageEvent<AcousticDspWorkerResponse> | ErrorEvent,
  ): void => {
    const message =
      'message' in event && typeof event.message === 'string' && event.message
        ? event.message
        : 'Acoustic DSP worker encountered an unexpected error.';
    this.consecutiveWorkerErrors += 1;
    this.rejectAllPending(new Error(message));
    this.disposeWorkerInstance();
  };

  constructor(factory: WorkerFactory = createDefaultAcousticWorker) {
    this.factory = factory;
  }

  get pendingCount(): number {
    return this.pending.size;
  }

  private ensureWorker(): WorkerLike | null {
    if (this.worker) return this.worker;
    if (this.consecutiveWorkerErrors >= AcousticDspClient.MAX_CONSECUTIVE_WORKER_ERRORS) {
      return null;
    }
    const created = this.factory();
    if (!created) return null;
    created.addEventListener('message', this.handleMessage);
    created.addEventListener('error', this.handleError);
    created.addEventListener('messageerror', this.handleError);
    this.worker = created;
    return created;
  }

  private disposeWorkerInstance(): void {
    if (!this.worker) return;
    try {
      this.worker.removeEventListener('message', this.handleMessage);
      this.worker.removeEventListener('error', this.handleError);
      this.worker.removeEventListener('messageerror', this.handleError);
      this.worker.terminate();
    } catch {
      // 销毁阶段忽略已关闭 Worker 异常
    }
    this.worker = null;
  }

  private rejectAllPending(reason: Error): void {
    for (const [id, entry] of this.pending.entries()) {
      this.pending.delete(id);
      entry.cleanupAbort?.();
      entry.reject(reason);
    }
  }

  cancelRequest(requestId: number, forSweep = false): void {
    const entry = this.pending.get(requestId);
    if (!entry) return;
    this.pending.delete(requestId);
    entry.cleanupAbort?.();
    entry.reject(createAbortError(forSweep));
  }

  async analyzeRoomSweep(
    recorded: Float64Array | Float32Array,
    signals: LogSweepSignals,
    options?: AnalyzeSweepAsyncOptions,
  ): Promise<RoomSweepAnalysisResult> {
    if (options?.signal?.aborted) {
      throw createAbortError(true);
    }

    const worker = this.ensureWorker();
    if (!worker) {
      return analyzeLogSweepRecording(recorded, signals, options?.analysisOptions);
    }

    const requestId = this.nextRequestId++;
    const canTransferRecorded =
      Boolean(options?.transferInputs) &&
      recorded instanceof Float64Array &&
      recorded.byteOffset === 0 &&
      recorded.byteLength === recorded.buffer.byteLength;
    const recBuffer = canTransferRecorded ? recorded : Float64Array.from(recorded);

    const canTransferSweep =
      Boolean(options?.transferInputs) &&
      signals.sweep.byteOffset === 0 &&
      signals.sweep.byteLength === signals.sweep.buffer.byteLength;
    const sweepBuffer = canTransferSweep ? signals.sweep : Float64Array.from(signals.sweep);

    const canTransferInv =
      Boolean(options?.transferInputs) &&
      signals.inverseFilter.byteOffset === 0 &&
      signals.inverseFilter.byteLength === signals.inverseFilter.buffer.byteLength;
    const invBuffer = canTransferInv
      ? signals.inverseFilter
      : Float64Array.from(signals.inverseFilter);

    // 去重 Transferable 列表防止同一底层 ArrayBuffer 重复移交触发 DataCloneError
    const transferSet = new Set<ArrayBuffer>();
    for (const buf of [recBuffer.buffer, sweepBuffer.buffer, invBuffer.buffer]) {
      if (buf instanceof ArrayBuffer) {
        transferSet.add(buf);
      }
    }
    const transferables: Transferable[] = [...transferSet];

    return new Promise<RoomSweepAnalysisResult>((resolve, reject) => {
      let cleanupAbort: (() => void) | undefined;
      if (options?.signal) {
        const onAbort = () => {
          this.cancelRequest(requestId, true);
        };
        options.signal.addEventListener('abort', onAbort, { once: true });
        cleanupAbort = () => {
          options.signal?.removeEventListener('abort', onAbort);
        };
      }

      this.pending.set(requestId, {
        resolve: resolve as (value: unknown) => void,
        reject,
        cleanupAbort,
      });

      const request: AcousticDspWorkerRequest = {
        type: 'analyze_room_sweep',
        requestId,
        recorded: recBuffer,
        sweep: sweepBuffer,
        inverseFilter: invBuffer,
        config: { ...signals.config },
        options: options?.analysisOptions ? { ...options.analysisOptions } : undefined,
      };
      try {
        worker.postMessage(request, transferables);
      } catch (err) {
        this.pending.delete(requestId);
        cleanupAbort?.();
        reject(err);
      }
    });
  }

  async parseFrequencyResponse(
    text: string,
    options?: ParseFrAsyncOptions,
  ): Promise<ParseFrAsyncResult> {
    if (options?.signal?.aborted) {
      throw createAbortError(false);
    }

    if (!text.trim()) {
      return { points: [], count: 0, usedWorker: false };
    }

    const shouldUseWorker =
      Boolean(options?.forceWorker) || text.length > WORKER_FR_PARSE_THRESHOLD_BYTES;
    const worker = shouldUseWorker ? this.ensureWorker() : null;
    if (!worker) {
      const points = parseFrequencyResponseText(text);
      return { points, count: points.length, usedWorker: false };
    }

    const requestId = this.nextRequestId++;
    return new Promise<ParseFrAsyncResult>((resolve, reject) => {
      let cleanupAbort: (() => void) | undefined;
      if (options?.signal) {
        const onAbort = () => {
          this.cancelRequest(requestId, false);
        };
        options.signal.addEventListener('abort', onAbort, { once: true });
        cleanupAbort = () => {
          options.signal?.removeEventListener('abort', onAbort);
        };
      }

      this.pending.set(requestId, {
        resolve: resolve as (value: unknown) => void,
        reject,
        cleanupAbort,
      });

      try {
        worker.postMessage({
          type: 'parse_fr_text',
          requestId,
          text,
        });
      } catch (err) {
        this.pending.delete(requestId);
        cleanupAbort?.();
        reject(err);
      }
    });
  }

  dispose(): void {
    this.rejectAllPending(createAbortError(false));
    this.disposeWorkerInstance();
    this.consecutiveWorkerErrors = 0;
  }
}

export const acousticDspClient = new AcousticDspClient();
