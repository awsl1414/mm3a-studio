/**
 * 真实房间声学对数扫频（Farina Exponential Sine Sweep）采集与反卷积频响提取引擎。
 *
 * 架构分层：
 * 1. 纯数学 DSP 核心（零 DOM / Web Audio 依赖，100% 可在 Vitest 中用合成 Biquad 滤波器验证精度）：
 *    - 指数对数扫频信号 `x(t)` 与匹配逆滤波器 `x⁻¹(t)` 生成；
 *    - Radix-2 Cooley-Tukey FFT/IFFT 线性卷积反卷积；
 *    - 脉冲响应主峰定位、非对称 Hann 时域加窗（剥离谐波失真与远场底噪）及参考扫频自校准；
 *    - 1/N 倍频程平滑并输出标准 `(freq_hz, spl_db)` 测量点与 CSV，直接衔接 AutoEQ 求解闭环；
 * 2. Web Audio `AudioWorkletNode` 实时麦克风采集驱动（零弃用 `ScriptProcessorNode`，兼容严格 CSP `'self'`）。
 */

import { computeBiquadCoeffs } from './peq-math';
import type { PeqBand } from './types';
import { acousticDspClient } from './workers/acoustic-dsp-client';

export interface LogSweepConfig {
  sampleRateHz: number;
  startFreqHz: number;
  endFreqHz: number;
  durationSec: number;
  amplitude: number;
  fadeInMs: number;
  fadeOutMs: number;
  tailSilenceSec: number;
}

export interface LogSweepSignals {
  config: LogSweepConfig;
  sweep: Float64Array;
  inverseFilter: Float64Array;
  playbackBuffer: Float32Array;
}

export interface SweepFrPoint {
  freqHz: number;
  splDb: number;
}

export interface SweepAnalysisOptions {
  /** 频响提取起始频率（默认 25 Hz）。 */
  minFreqHz?: number;
  /** 频响提取截止频率（默认 18_000 Hz）。 */
  maxFreqHz?: number;
  /** 对数等距采样点数（默认 48 点）。 */
  pointCount?: number;
  /** 分数倍频程平滑宽度（如 6 表示 1/6 倍频程平滑，0 表示不平滑）。 */
  octaveSmoothingFraction?: number;
  /** 主峰前时域窗长（ms），用于剔除非线性谐波伪峰（默认 6 ms）。 */
  prePeakWindowMs?: number;
  /** 主峰后时域窗长（ms），覆盖直达声与桌面近场早期反射（默认 45 ms）。 */
  postPeakWindowMs?: number;
  /** 最小有效信号峰值（线性幅度），低于此值判定麦克风无声或仅环境底噪。 */
  minSignalPeak?: number;
  /** 最低有效脉冲信噪比（dB），低于此值判定为静音或无效噪声录音。 */
  minSnrDb?: number;
}

export interface RoomSweepAnalysisResult {
  points: SweepFrPoint[];
  csvText: string;
  peakInputDbfs: number;
  clippingDetected: boolean;
  estimatedLatencyMs: number;
  snrEstimateDb: number;
  sampleRateHz: number;
}

export type RoomSweepPhase = 'preparing' | 'sweeping' | 'analyzing' | 'completed';

export interface LiveRoomSweepOptions {
  sweepConfig?: Partial<LogSweepConfig>;
  analysisOptions?: SweepAnalysisOptions;
  workletUrl?: string;
  signal?: AbortSignal;
  onProgress?: (phase: RoomSweepPhase, progress: number) => void;
}

export type RoomSweepErrorCode =
  | 'web_audio_unavailable'
  | 'mic_permission_denied'
  | 'sweep_aborted'
  | 'signal_too_quiet'
  | 'invalid_recording';

export class RoomSweepError extends Error {
  readonly code: RoomSweepErrorCode;

  constructor(code: RoomSweepErrorCode, message: string) {
    super(message);
    this.name = 'RoomSweepError';
    this.code = code;
  }
}

export const DEFAULT_LOG_SWEEP_CONFIG: Readonly<LogSweepConfig> = {
  sampleRateHz: 48_000,
  startFreqHz: 20,
  endFreqHz: 20_000,
  durationSec: 3.0,
  amplitude: 0.25,
  fadeInMs: 30,
  fadeOutMs: 30,
  tailSilenceSec: 0.35,
};

const CLIPPING_PEAK_THRESHOLD = 0.98;
const MIN_MAGNITUDE_FLOOR = 1e-12;
const REFERENCE_SPL_OFFSET_DB = 80.0;

/** 返回大于等于 `n` 的最小 2 的整数次幂。 */
export function nextPowerOfTwo(n: number): number {
  let p = 1;
  while (p < n) {
    p <<= 1;
  }
  return p;
}

/**
 * 原地 Radix-2 Cooley-Tukey 复数 FFT / IFFT。
 * 要求 `re.length === im.length` 且为 2 的幂。
 */
export function fftRadix2(re: Float64Array, im: Float64Array, inverse = false): void {
  const n = re.length;
  if (n <= 1 || (n & (n - 1)) !== 0 || im.length !== n) {
    return;
  }

  // 位反转置换
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    while (j & bit) {
      j ^= bit;
      bit >>= 1;
    }
    j ^= bit;
    if (i < j) {
      const tr = re[i];
      re[i] = re[j];
      re[j] = tr;
      const ti = im[i];
      im[i] = im[j];
      im[j] = ti;
    }
  }

  const sign = inverse ? 1 : -1;
  for (let len = 2; len <= n; len <<= 1) {
    const half = len >> 1;
    const angleStep = (sign * 2 * Math.PI) / len;
    const wStepRe = Math.cos(angleStep);
    const wStepIm = Math.sin(angleStep);

    for (let start = 0; start < n; start += len) {
      let wRe = 1.0;
      let wIm = 0.0;
      for (let k = 0; k < half; k++) {
        const evenIdx = start + k;
        const oddIdx = evenIdx + half;
        const oddRe = re[oddIdx] * wRe - im[oddIdx] * wIm;
        const oddIm = re[oddIdx] * wIm + im[oddIdx] * wRe;

        re[oddIdx] = re[evenIdx] - oddRe;
        im[oddIdx] = im[evenIdx] - oddIm;
        re[evenIdx] += oddRe;
        im[evenIdx] += oddIm;

        const nextWRe = wRe * wStepRe - wIm * wStepIm;
        wIm = wRe * wStepIm + wIm * wStepRe;
        wRe = nextWRe;
      }
    }
  }

  if (inverse) {
    const invN = 1 / n;
    for (let i = 0; i < n; i++) {
      re[i] *= invN;
      im[i] *= invN;
    }
  }
}

/** 通过零填充 FFT 执行精确线性卷积（长度 `a.length + b.length - 1`）。 */
export function convolveLinearFft(a: Float64Array, b: Float64Array): Float64Array {
  const outLen = a.length + b.length - 1;
  const fftSize = nextPowerOfTwo(outLen);

  const aRe = new Float64Array(fftSize);
  const aIm = new Float64Array(fftSize);
  const bRe = new Float64Array(fftSize);
  const bIm = new Float64Array(fftSize);

  aRe.set(a);
  bRe.set(b);

  fftRadix2(aRe, aIm, false);
  fftRadix2(bRe, bIm, false);

  for (let i = 0; i < fftSize; i++) {
    const re = aRe[i] * bRe[i] - aIm[i] * bIm[i];
    const im = aRe[i] * bIm[i] + aIm[i] * bRe[i];
    aRe[i] = re;
    aIm[i] = im;
  }

  fftRadix2(aRe, aIm, true);
  return aRe.subarray(0, outLen);
}

/**
 * 生成 Farina 指数对数正弦扫频信号与匹配逆滤波器。
 *
 * 逆滤波器采用时间反转并乘以 `e^{-t/L}` 的幅度包络补偿对数扫频每倍频程 `-3 dB/oct` 功率谱斜率，
 * 使 `sweep * inverseFilter` 产生近似全频段平坦的脉冲响应。
 */
export function generateLogSweep(partial?: Partial<LogSweepConfig>): LogSweepSignals {
  const config: LogSweepConfig = { ...DEFAULT_LOG_SWEEP_CONFIG, ...partial };
  const sampleRate = Math.max(8_000, Math.round(config.sampleRateHz));
  const f1 = Math.max(10, Math.min(config.startFreqHz, sampleRate * 0.45));
  const f2 = Math.max(f1 * 1.5, Math.min(config.endFreqHz, sampleRate * 0.48));
  const sweepSamples = Math.max(512, Math.round(config.durationSec * sampleRate));
  const tailSamples = Math.max(0, Math.round(config.tailSilenceSec * sampleRate));
  const duration = sweepSamples / sampleRate;

  const sweep = new Float64Array(sweepSamples);
  const inverseFilter = new Float64Array(sweepSamples);
  const ratio = f2 / f1;
  const lnRatio = Math.log(ratio);
  const rateL = duration / lnRatio;

  const fadeInSamples = Math.min(
    Math.floor(sweepSamples / 4),
    Math.max(1, Math.round((config.fadeInMs / 1_000) * sampleRate)),
  );
  const fadeOutSamples = Math.min(
    Math.floor(sweepSamples / 4),
    Math.max(1, Math.round((config.fadeOutMs / 1_000) * sampleRate)),
  );

  for (let i = 0; i < sweepSamples; i++) {
    const t = i / sampleRate;
    const phase = 2 * Math.PI * f1 * rateL * (Math.exp(t / rateL) - 1);
    let win = 1.0;
    if (i < fadeInSamples) {
      win = 0.5 * (1 - Math.cos((Math.PI * i) / fadeInSamples));
    } else if (i >= sweepSamples - fadeOutSamples) {
      const rem = sweepSamples - 1 - i;
      win = 0.5 * (1 - Math.cos((Math.PI * rem) / fadeOutSamples));
    }
    sweep[i] = config.amplitude * win * Math.sin(phase);
  }

  for (let i = 0; i < sweepSamples; i++) {
    const revIdx = sweepSamples - 1 - i;
    const tRev = revIdx / sampleRate;
    // 指数扫频低频驻留时间长、高频驻留时间短（能量 ∝ 1/f ∝ e^{-t/L}），
    // 逆滤波器必须按 e^{(t - T)/L} 对高频加权以恢复全频段平坦脉冲响应。
    const compensation = Math.exp((tRev - duration) / rateL);
    inverseFilter[i] = sweep[revIdx] * compensation;
  }

  const playbackBuffer = new Float32Array(sweepSamples + tailSamples);
  for (let i = 0; i < sweepSamples; i++) {
    playbackBuffer[i] = sweep[i];
  }

  return {
    config: { ...config, sampleRateHz: sampleRate, startFreqHz: f1, endFreqHz: f2 },
    sweep,
    inverseFilter,
    playbackBuffer,
  };
}

/**
 * 在主峰周围施加非对称 Tukey 窗（主能量区保持平坦 `w = 1.0`，仅在前后边缘施加余弦淡入淡出），
 * 既剥离峰前非线性谐波失真与峰后远场噪声，又完整保留低频高 Q 谐振器的冲激衰减尾音。
 */
function extractWindowedImpulse(
  ir: Float64Array,
  peakIndex: number,
  preSamples: number,
  postSamples: number,
  fftSize: number,
): Float64Array {
  const out = new Float64Array(fftSize);
  const start = Math.max(0, peakIndex - preSamples);
  const end = Math.min(ir.length - 1, peakIndex + postSamples);
  const preLen = Math.max(1, peakIndex - start);
  const postLen = Math.max(1, end - peakIndex);
  const preTaper = Math.max(1, Math.floor(preLen * 0.5));
  const postFlat = Math.floor(postLen * 0.75);
  const postTaper = Math.max(1, postLen - postFlat);

  for (let i = start; i <= end; i++) {
    const offset = i - start;
    if (offset >= fftSize) break;
    let w = 1.0;
    if (i < start + preTaper) {
      w = 0.5 * (1 - Math.cos((Math.PI * (i - start)) / preTaper));
    } else if (i > peakIndex + postFlat) {
      const taperPos = i - (peakIndex + postFlat);
      w = 0.5 * (1 + Math.cos((Math.PI * taperPos) / postTaper));
    }
    out[offset] = ir[i] * w;
  }
  return out;
}

/** 格式化频响点为 AutoEQ / REW 兼容的 CSV 文本（`Freq(Hz), SPL(dB)`）。 */
export function formatSweepPointsToCsv(points: readonly SweepFrPoint[]): string {
  const lines = ['# Freq(Hz), SPL(dB)'];
  for (const pt of points) {
    lines.push(`${pt.freqHz.toFixed(1)}, ${pt.splDb.toFixed(2)}`);
  }
  return lines.join('\n');
}

/**
 * 对录制的扫频音频执行反卷积、主峰加窗自校准与分数倍频程平滑，输出可直接送入 AutoEQ 的频响曲线。
 */
export function analyzeLogSweepRecording(
  recorded: Float64Array | Float32Array,
  signals: LogSweepSignals,
  options?: SweepAnalysisOptions,
): RoomSweepAnalysisResult {
  const sampleRateHz = signals.config.sampleRateHz;
  const minSignalPeak = options?.minSignalPeak ?? 2e-3;
  const minSnrDb = options?.minSnrDb ?? 8.0;

  if (recorded.length < signals.sweep.length) {
    throw new RoomSweepError(
      'invalid_recording',
      'Recorded sweep buffer is shorter than the excitation sweep.',
    );
  }

  const recF64 = recorded instanceof Float64Array ? recorded : Float64Array.from(recorded);
  let peakLinear = 0;
  for (let i = 0; i < recF64.length; i++) {
    const abs = Math.abs(recF64[i]);
    if (abs > peakLinear) peakLinear = abs;
  }
  if (!Number.isFinite(peakLinear) || peakLinear < minSignalPeak) {
    throw new RoomSweepError(
      'signal_too_quiet',
      'Microphone level is too quiet to extract a reliable room response.',
    );
  }

  const peakInputDbfs = 20 * Math.log10(Math.max(peakLinear, MIN_MAGNITUDE_FLOOR));
  const clippingDetected = peakLinear >= CLIPPING_PEAK_THRESHOLD;

  // 1. 对实测录音与参考扫频分别与逆滤波器做线性卷积，得到脉冲响应 h(t) 与参考脉冲响应 h_ref(t)
  const measuredIr = convolveLinearFft(recF64, signals.inverseFilter);
  const referenceIr = convolveLinearFft(signals.sweep, signals.inverseFilter);

  // 2. 定位参考主峰与实测主峰（在理论零延迟附近至 +500 ms 内查找实测主峰，避免误锁谐波伪峰）
  let refPeakIdx = 0;
  let refPeakVal = 0;
  for (let i = 0; i < referenceIr.length; i++) {
    const v = Math.abs(referenceIr[i]);
    if (v > refPeakVal) {
      refPeakVal = v;
      refPeakIdx = i;
    }
  }

  const maxLatencySamples = Math.round(0.5 * sampleRateHz);
  const searchStart = Math.max(0, refPeakIdx - Math.round(0.01 * sampleRateHz));
  const searchEnd = Math.min(measuredIr.length - 1, refPeakIdx + maxLatencySamples);
  let measPeakIdx = refPeakIdx;
  let measPeakVal = 0;
  for (let i = searchStart; i <= searchEnd; i++) {
    const v = Math.abs(measuredIr[i]);
    if (v > measPeakVal) {
      measPeakVal = v;
      measPeakIdx = i;
    }
  }

  const estimatedLatencyMs = Math.max(0, ((measPeakIdx - refPeakIdx) / sampleRateHz) * 1_000);

  // 估计信噪比：主峰峰值相对主峰之前远离谐波区的安静底噪 RMS
  const noiseEnd = Math.max(0, Math.min(measuredIr.length, Math.floor(refPeakIdx * 0.25)));
  let noiseSumSq = 0;
  for (let i = 0; i < noiseEnd; i++) {
    noiseSumSq += measuredIr[i] * measuredIr[i];
  }
  const noiseRms = noiseEnd > 0 ? Math.sqrt(noiseSumSq / noiseEnd) : MIN_MAGNITUDE_FLOOR;
  const snrEstimateDb = Math.max(
    0,
    Math.min(
      120,
      20 *
        Math.log10(
          Math.max(measPeakVal, MIN_MAGNITUDE_FLOOR) / Math.max(noiseRms, MIN_MAGNITUDE_FLOOR),
        ),
    ),
  );
  if (!Number.isFinite(snrEstimateDb) || snrEstimateDb < minSnrDb) {
    throw new RoomSweepError(
      'signal_too_quiet',
      `Sweep SNR (${snrEstimateDb.toFixed(1)} dB) is below the minimum valid threshold (${minSnrDb} dB).`,
    );
  }

  // 3. 对实测与参考 IR 施加完全一致的非对称 Hann 时域窗并做 FFT，自校准消除扫频淡入淡出纹波
  const preSamples = Math.max(
    8,
    Math.round(((options?.prePeakWindowMs ?? 6) / 1_000) * sampleRateHz),
  );
  const postSamples = Math.max(
    64,
    Math.round(((options?.postPeakWindowMs ?? 45) / 1_000) * sampleRateHz),
  );
  const windowTotal = preSamples + postSamples + 1;
  const spectrumFftSize = nextPowerOfTwo(Math.max(4_096, windowTotal * 2));

  const measWin = extractWindowedImpulse(
    measuredIr,
    measPeakIdx,
    preSamples,
    postSamples,
    spectrumFftSize,
  );
  const refWin = extractWindowedImpulse(
    referenceIr,
    refPeakIdx,
    preSamples,
    postSamples,
    spectrumFftSize,
  );

  const measIm = new Float64Array(spectrumFftSize);
  const refIm = new Float64Array(spectrumFftSize);
  fftRadix2(measWin, measIm, false);
  fftRadix2(refWin, refIm, false);

  const halfBins = spectrumFftSize / 2;
  const binWidthHz = sampleRateHz / spectrumFftSize;
  const rawDb = new Float64Array(halfBins + 1);
  for (let k = 0; k <= halfBins; k++) {
    const measMag = Math.hypot(measWin[k], measIm[k]);
    const refMag = Math.hypot(refWin[k], refIm[k]);
    const ratio = measMag / Math.max(refMag, MIN_MAGNITUDE_FLOOR);
    rawDb[k] = 20 * Math.log10(Math.max(ratio, MIN_MAGNITUDE_FLOOR));
  }

  // 4. 在对数等距频点上执行分数倍频程能量平均平滑
  const minFreqHz = Math.max(signals.config.startFreqHz, options?.minFreqHz ?? 25);
  const maxFreqHz = Math.min(signals.config.endFreqHz * 0.9, options?.maxFreqHz ?? 18_000);
  const pointCount = Math.max(8, Math.round(options?.pointCount ?? 48));
  const smoothFraction = options?.octaveSmoothingFraction ?? 6;
  const halfOctaveFactor = smoothFraction > 0 ? 2 ** (0.5 / smoothFraction) : 1;

  const logMin = Math.log(minFreqHz);
  const logMax = Math.log(maxFreqHz);
  const rawPoints: SweepFrPoint[] = [];

  for (let i = 0; i < pointCount; i++) {
    const t = pointCount === 1 ? 0 : i / (pointCount - 1);
    const centerFreq = Math.exp(logMin + (logMax - logMin) * t);

    let dbValue: number;
    if (smoothFraction <= 0) {
      const exactBin = centerFreq / binWidthHz;
      const b0 = Math.max(1, Math.min(halfBins - 1, Math.floor(exactBin)));
      const frac = exactBin - b0;
      dbValue = rawDb[b0] * (1 - frac) + rawDb[b0 + 1] * frac;
    } else {
      const loBin = Math.max(1, Math.floor(centerFreq / halfOctaveFactor / binWidthHz));
      const hiBin = Math.min(halfBins, Math.ceil((centerFreq * halfOctaveFactor) / binWidthHz));
      let sumPower = 0;
      let count = 0;
      for (let b = loBin; b <= hiBin; b++) {
        sumPower += 10 ** (rawDb[b] / 10);
        count += 1;
      }
      dbValue = count > 0 ? 10 * Math.log10(Math.max(sumPower / count, MIN_MAGNITUDE_FLOOR)) : 0;
    }

    rawPoints.push({
      freqHz: Math.round(centerFreq * 10) / 10,
      splDb: Math.round((REFERENCE_SPL_OFFSET_DB + dbValue) * 100) / 100,
    });
  }

  return {
    points: rawPoints,
    csvText: formatSweepPointsToCsv(rawPoints),
    peakInputDbfs: Math.round(peakInputDbfs * 10) / 10,
    clippingDetected,
    estimatedLatencyMs: Math.round(estimatedLatencyMs * 10) / 10,
    snrEstimateDb: Math.round(snrEstimateDb * 10) / 10,
    sampleRateHz,
  };
}

/**
 * 在时域对信号施加一组 RBJ 二阶 IIR 滤波器（直接复用 `peq-math.ts::computeBiquadCoeffs` 唯一真相源）。
 */
export function applyBiquadChainToSignal(
  input: Float64Array,
  bands: readonly PeqBand[],
  sampleRateHz: number,
): Float64Array {
  let signal = Float64Array.from(input);

  for (const band of bands) {
    if (band.filter_type === 'Off') continue;
    const { b0, b1, b2, a1, a2 } = computeBiquadCoeffs(band, sampleRateHz);

    const next = new Float64Array(signal.length);
    let z1 = 0;
    let z2 = 0;
    for (let i = 0; i < signal.length; i++) {
      const x = signal[i];
      const y = b0 * x + z1;
      z1 = b1 * x - a1 * y + z2;
      z2 = b2 * x - a2 * y;
      next[i] = y;
    }
    signal = next;
  }

  return signal;
}

/**
 * 调用浏览器 / WebView 原生 Web Audio `AudioWorkletNode` 与麦克风执行一次真实房间对数扫频测量。
 */
export async function captureRoomLogSweep(
  options?: LiveRoomSweepOptions,
): Promise<RoomSweepAnalysisResult> {
  if (
    typeof window === 'undefined' ||
    typeof navigator === 'undefined' ||
    !navigator.mediaDevices?.getUserMedia ||
    typeof AudioContext === 'undefined'
  ) {
    throw new RoomSweepError(
      'web_audio_unavailable',
      'Web Audio API or microphone capture is unavailable in this environment.',
    );
  }

  if (options?.signal?.aborted) {
    throw new RoomSweepError('sweep_aborted', 'Room sweep cancelled before start.');
  }

  const assertNotAborted = (message: string): void => {
    if (options?.signal?.aborted) {
      throw new RoomSweepError('sweep_aborted', message);
    }
  };

  let stream: MediaStream | null = null;
  let audioCtx: AudioContext | null = null;
  let micSource: MediaStreamAudioSourceNode | null = null;
  let workletNode: AudioWorkletNode | null = null;
  let sourceNode: AudioBufferSourceNode | null = null;
  let progressTimer: ReturnType<typeof setInterval> | null = null;
  let tailTimer: ReturnType<typeof setTimeout> | null = null;
  let safetyTimeout: ReturnType<typeof setTimeout> | null = null;
  const clearTimers = () => {
    if (progressTimer) {
      clearInterval(progressTimer);
      progressTimer = null;
    }
    if (tailTimer) {
      clearTimeout(tailTimer);
      tailTimer = null;
    }
    if (safetyTimeout) {
      clearTimeout(safetyTimeout);
      safetyTimeout = null;
    }
  };

  const chunks: Float32Array[] = [];
  let totalFrames = 0;

  try {
    options?.onProgress?.('preparing', 0.05);

    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          echoCancellation: false,
          noiseSuppression: false,
          autoGainControl: false,
          channelCount: 1,
        },
      });
    } catch (err) {
      throw new RoomSweepError(
        'mic_permission_denied',
        err instanceof Error ? err.message : 'Microphone permission denied.',
      );
    }

    assertNotAborted('Room sweep cancelled after microphone acquisition.');

    audioCtx = new AudioContext({
      sampleRate: options?.sweepConfig?.sampleRateHz ?? DEFAULT_LOG_SWEEP_CONFIG.sampleRateHz,
    });

    if (audioCtx.state === 'suspended') {
      await audioCtx.resume();
    }

    assertNotAborted('Room sweep cancelled after audio context resume.');

    const workletUrl = options?.workletUrl ?? '/room-sweep-worklet.js';
    await audioCtx.audioWorklet.addModule(workletUrl);

    assertNotAborted('Room sweep cancelled after worklet load.');

    const signals = generateLogSweep({
      ...options?.sweepConfig,
      sampleRateHz: audioCtx.sampleRate,
    });

    micSource = audioCtx.createMediaStreamSource(stream);
    workletNode = new AudioWorkletNode(audioCtx, 'room-sweep-capture-processor', {
      numberOfInputs: 1,
      numberOfOutputs: 0,
      channelCount: 1,
    });
    workletNode.port.onmessage = (event: MessageEvent<ArrayBuffer>) => {
      if (event.data instanceof ArrayBuffer) {
        const chunk = new Float32Array(event.data);
        chunks.push(chunk);
        totalFrames += chunk.length;
      }
    };
    micSource.connect(workletNode);

    const playbackAudioBuffer = audioCtx.createBuffer(
      1,
      signals.playbackBuffer.length,
      audioCtx.sampleRate,
    );
    playbackAudioBuffer.copyToChannel(new Float32Array(signals.playbackBuffer), 0);

    sourceNode = audioCtx.createBufferSource();
    sourceNode.buffer = playbackAudioBuffer;
    sourceNode.connect(audioCtx.destination);

    assertNotAborted('Room sweep cancelled before playback.');

    const activeCtx = audioCtx;
    const totalDurationMs = (signals.playbackBuffer.length / activeCtx.sampleRate) * 1_000 + 120;
    const startedAt = Date.now();
    options?.onProgress?.('sweeping', 0.1);

    await new Promise<void>((resolve, reject) => {
      let settled = false;
      const cleanup = () => {
        clearTimers();
        activeCtx.onstatechange = null;
        options?.signal?.removeEventListener('abort', onAbort);
      };
      const stopSourceSafely = () => {
        try {
          sourceNode?.stop();
        } catch {
          // 节点尚未启动或已停止时忽略
        }
      };
      const onAbort = () => {
        if (settled) return;
        settled = true;
        cleanup();
        stopSourceSafely();
        reject(new RoomSweepError('sweep_aborted', 'Room sweep cancelled by user.'));
      };

      options?.signal?.addEventListener('abort', onAbort, { once: true });
      if (options?.signal?.aborted) {
        onAbort();
        return;
      }

      activeCtx.onstatechange = () => {
        if (settled) return;
        const state = activeCtx.state as string;
        if (state === 'closed' || state === 'suspended' || state === 'interrupted') {
          settled = true;
          cleanup();
          stopSourceSafely();
          reject(
            new RoomSweepError(
              'invalid_recording',
              `Audio context entered unexpected state: ${state}.`,
            ),
          );
        }
      };

      safetyTimeout = setTimeout(() => {
        if (settled) return;
        settled = true;
        cleanup();
        stopSourceSafely();
        reject(
          new RoomSweepError('invalid_recording', 'Room sweep playback timed out before ending.'),
        );
      }, totalDurationMs + 2_500);

      progressTimer = setInterval(() => {
        const elapsed = Date.now() - startedAt;
        const ratio = Math.min(0.88, 0.1 + (elapsed / totalDurationMs) * 0.78);
        options?.onProgress?.('sweeping', ratio);
      }, 60);

      if (sourceNode) {
        sourceNode.onended = () => {
          if (settled) return;
          // 预留 100 ms 尾音缓冲确保 worklet 全部帧送达
          tailTimer = setTimeout(() => {
            if (settled) return;
            settled = true;
            cleanup();
            resolve();
          }, 100);
        };
        sourceNode.start();
      }
    });

    assertNotAborted('Room sweep cancelled before analysis.');

    workletNode.port.postMessage({ type: 'stop' });
    options?.onProgress?.('analyzing', 0.92);

    const merged = new Float64Array(totalFrames);
    let offset = 0;
    for (const chunk of chunks) {
      merged.set(chunk, offset);
      offset += chunk.length;
    }

    const analysis = await acousticDspClient.analyzeRoomSweep(merged, signals, {
      analysisOptions: options?.analysisOptions,
      signal: options?.signal,
      transferInputs: true,
    });
    assertNotAborted('Room sweep cancelled during analysis.');
    options?.onProgress?.('completed', 1.0);
    return analysis;
  } finally {
    clearTimers();
    if (audioCtx) audioCtx.onstatechange = null;
    for (const node of [sourceNode, micSource]) {
      try {
        node?.disconnect();
      } catch {
        // ignore disconnect error during cleanup
      }
    }
    try {
      workletNode?.port.postMessage({ type: 'stop' });
      workletNode?.disconnect();
    } catch {
      // ignore disconnect error during cleanup
    }
    if (stream) {
      for (const track of stream.getTracks()) track.stop();
    }
    if (audioCtx && audioCtx.state !== 'closed') {
      try {
        await audioCtx.close();
      } catch {
        // AudioContext already closed
      }
    }
  }
}
