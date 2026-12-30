/**
 * 声学重算力 Web Worker（零 DOM / 零外部网络 / 严格遵循 CSP 'self'）：
 * 承载 512K 点 Farina 扫频 FFT 反卷积与大体积 FR CSV 文本解析，彻底消除主线程 > 50 ms 长任务。
 */

import { parseFrequencyResponseText } from '../peq-math';
import {
  analyzeLogSweepRecording,
  type LogSweepConfig,
  type RoomSweepAnalysisResult,
  RoomSweepError,
  type RoomSweepErrorCode,
  type SweepAnalysisOptions,
} from '../room-sweep';
import type { FrPointDto } from '../types';

export interface AnalyzeSweepWorkerRequest {
  type: 'analyze_room_sweep';
  requestId: number;
  recorded: Float64Array;
  sweep: Float64Array;
  inverseFilter: Float64Array;
  config: LogSweepConfig;
  options?: SweepAnalysisOptions;
}

export interface ParseFrTextWorkerRequest {
  type: 'parse_fr_text';
  requestId: number;
  text: string;
}

export type AcousticDspWorkerRequest = AnalyzeSweepWorkerRequest | ParseFrTextWorkerRequest;

export interface AnalyzeSweepWorkerResponse {
  type: 'analyze_room_sweep_result';
  requestId: number;
  result: RoomSweepAnalysisResult;
}

export interface ParseFrTextWorkerResponse {
  type: 'parse_fr_text_result';
  requestId: number;
  points: FrPointDto[];
  count: number;
}

export interface AcousticDspWorkerErrorResponse {
  type: 'error';
  requestId: number;
  errorCode?: RoomSweepErrorCode;
  message: string;
}

export type AcousticDspWorkerResponse =
  AnalyzeSweepWorkerResponse | ParseFrTextWorkerResponse | AcousticDspWorkerErrorResponse;

/** 纯分发处理器（导出供 Vitest 在无浏览器 Worker 线程下直接端到端验证协议）。 */
export function handleAcousticDspRequest(
  request: AcousticDspWorkerRequest,
): AcousticDspWorkerResponse {
  try {
    if (request.type === 'analyze_room_sweep') {
      const result = analyzeLogSweepRecording(
        request.recorded,
        {
          config: request.config,
          sweep: request.sweep,
          inverseFilter: request.inverseFilter,
          playbackBuffer: new Float32Array(0),
        },
        request.options,
      );
      return {
        type: 'analyze_room_sweep_result',
        requestId: request.requestId,
        result,
      };
    }

    const points = parseFrequencyResponseText(request.text);
    return {
      type: 'parse_fr_text_result',
      requestId: request.requestId,
      points,
      count: points.length,
    };
  } catch (err) {
    if (err instanceof RoomSweepError) {
      return {
        type: 'error',
        requestId: request.requestId,
        errorCode: err.code,
        message: err.message,
      };
    }
    return {
      type: 'error',
      requestId: request.requestId,
      message: err instanceof Error ? err.message : String(err),
    };
  }
}

interface WorkerGlobalLike {
  addEventListener: (
    type: 'message',
    listener: (event: MessageEvent<AcousticDspWorkerRequest>) => void,
  ) => void;
  postMessage: (message: AcousticDspWorkerResponse) => void;
}

const workerScope =
  typeof self !== 'undefined' &&
  typeof (self as unknown as WorkerGlobalLike).postMessage === 'function' &&
  typeof window === 'undefined'
    ? (self as unknown as WorkerGlobalLike)
    : null;

if (workerScope) {
  workerScope.addEventListener('message', (event) => {
    const response = handleAcousticDspRequest(event.data);
    workerScope.postMessage(response);
  });
}
