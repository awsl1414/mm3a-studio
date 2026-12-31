/**
 * 纯函数二阶双二阶（Biquad）声学频响计算，用于在官网 PEQ 演示中渲染真实的 20 Hz - 20 kHz 对数幅频曲线。
 */
export interface PeqBandSpec {
  id: number;
  freqHz: number;
  gainDb: number;
  q: number;
  type: 'pk' | 'ls' | 'hs';
}

export interface PeqPresetProfile {
  id: string;
  labelZh: string;
  labelEn: string;
  summaryZh: string;
  summaryEn: string;
  preGainDb: number;
  bands: readonly PeqBandSpec[];
}

export const PEQ_PREVIEW_PRESETS: readonly PeqPresetProfile[] = [
  {
    id: 'monitor',
    labelZh: '监听平直',
    labelEn: 'Flat',
    summaryZh: '0.0 dB 参考基线，保留 MM3A 双功放 2.5 kHz 主动分频原声响应',
    summaryEn: '0.0 dB reference baseline preserving the native 2.5 kHz active crossover response',
    preGainDb: 0,
    bands: [
      { id: 1, freqHz: 62, gainDb: 0.0, q: 1.0, type: 'ls' },
      { id: 2, freqHz: 250, gainDb: 0.0, q: 1.4, type: 'pk' },
      { id: 3, freqHz: 1800, gainDb: 0.0, q: 1.2, type: 'pk' },
      { id: 4, freqHz: 8000, gainDb: 0.0, q: 0.9, type: 'hs' },
    ],
  },
  {
    id: 'vdsf',
    labelZh: 'VDSF 人声',
    labelEn: 'VDSF Vocal',
    summaryZh: '温和收敛桌面 180 Hz 反射，微抬 2.8 kHz 人声清晰度与极高频空气感',
    summaryEn: 'Tames 180 Hz desk boundary bloom while lifting 2.8 kHz vocal presence',
    preGainDb: -2.6,
    bands: [
      { id: 1, freqHz: 58, gainDb: 1.4, q: 0.85, type: 'ls' },
      { id: 2, freqHz: 180, gainDb: -2.4, q: 1.6, type: 'pk' },
      { id: 3, freqHz: 2800, gainDb: 2.2, q: 1.3, type: 'pk' },
      { id: 4, freqHz: 11500, gainDb: 1.6, q: 0.8, type: 'hs' },
    ],
  },
  {
    id: 'sub-bass',
    labelZh: '低频延伸',
    labelEn: 'Sub-Bass',
    summaryZh: '近场小音量补偿 55 Hz 氛围，自动预留 -4.0 dB 防削波余量',
    summaryEn: 'Near-field low-volume 55 Hz warmth with automatic -4.0 dB anti-clipping headroom',
    preGainDb: -4.0,
    bands: [
      { id: 1, freqHz: 55, gainDb: 3.6, q: 0.75, type: 'ls' },
      { id: 2, freqHz: 145, gainDb: -1.6, q: 1.8, type: 'pk' },
      { id: 3, freqHz: 4200, gainDb: 0.8, q: 1.1, type: 'pk' },
      { id: 4, freqHz: 12000, gainDb: -0.6, q: 0.8, type: 'hs' },
    ],
  },
  {
    id: 'room-cal',
    labelZh: '房间校准',
    labelEn: 'Room EQ',
    summaryZh: '模拟麦克风扫频后自动求解的驻波衰减与桌面反射补偿（支持 APO / REW 导出）',
    summaryEn:
      'Simulated room-mode correction from microphone sweep with Equalizer APO / REW export',
    preGainDb: -1.8,
    bands: [
      { id: 1, freqHz: 78, gainDb: -4.8, q: 3.2, type: 'pk' },
      { id: 2, freqHz: 142, gainDb: 1.6, q: 2.1, type: 'pk' },
      { id: 3, freqHz: 310, gainDb: -2.8, q: 1.9, type: 'pk' },
      { id: 4, freqHz: 5800, gainDb: 1.4, q: 1.2, type: 'pk' },
    ],
  },
];

const FS = 48000;
const MIN_FREQ = 20;
const MAX_FREQ = 20000;
const MIN_DB = -9;
const MAX_DB = 9;

function biquadGainDbAt(band: PeqBandSpec, freq: number): number {
  if (Math.abs(band.gainDb) < 0.001) {
    return 0;
  }
  const a = 10 ** (band.gainDb / 40);
  const w0 = (2 * Math.PI * band.freqHz) / FS;
  const cosW0 = Math.cos(w0);
  const sinW0 = Math.sin(w0);
  const alpha = sinW0 / (2 * Math.max(0.25, band.q));

  let b0 = 1;
  let b1 = 0;
  let b2 = 0;
  let a0 = 1;
  let a1 = 0;
  let a2 = 0;

  if (band.type === 'pk') {
    b0 = 1 + alpha * a;
    b1 = -2 * cosW0;
    b2 = 1 - alpha * a;
    a0 = 1 + alpha / a;
    a1 = -2 * cosW0;
    a2 = 1 - alpha / a;
  } else if (band.type === 'ls') {
    const twoSqrtAAlpha = 2 * Math.sqrt(a) * alpha;
    b0 = a * (a + 1 - (a - 1) * cosW0 + twoSqrtAAlpha);
    b1 = 2 * a * (a - 1 - (a + 1) * cosW0);
    b2 = a * (a + 1 - (a - 1) * cosW0 - twoSqrtAAlpha);
    a0 = a + 1 + (a - 1) * cosW0 + twoSqrtAAlpha;
    a1 = -2 * (a - 1 + (a + 1) * cosW0);
    a2 = a + 1 + (a - 1) * cosW0 - twoSqrtAAlpha;
  } else {
    const twoSqrtAAlpha = 2 * Math.sqrt(a) * alpha;
    b0 = a * (a + 1 + (a - 1) * cosW0 + twoSqrtAAlpha);
    b1 = -2 * a * (a - 1 + (a + 1) * cosW0);
    b2 = a * (a + 1 + (a - 1) * cosW0 - twoSqrtAAlpha);
    a0 = a + 1 - (a - 1) * cosW0 + twoSqrtAAlpha;
    a1 = 2 * (a - 1 - (a + 1) * cosW0);
    a2 = a + 1 - (a - 1) * cosW0 - twoSqrtAAlpha;
  }

  const w = (2 * Math.PI * freq) / FS;
  const phi = Math.sin(w / 2) ** 2;
  const b0n = b0 / a0;
  const b1n = b1 / a0;
  const b2n = b2 / a0;
  const a1n = a1 / a0;
  const a2n = a2 / a0;

  const num =
    (b0n + b1n + b2n) ** 2 -
    4 * (b0n * b1n + 4 * b0n * b2n + b1n * b2n) * phi +
    16 * b0n * b2n * phi * phi;
  const den = (1 + a1n + a2n) ** 2 - 4 * (a1n + 4 * a2n + a1n * a2n) * phi + 16 * a2n * phi * phi;

  if (num <= 0 || den <= 0) {
    return 0;
  }
  return 10 * Math.log10(num / den);
}

export function freqToX(freq: number, width: number, padX: number): number {
  const ratio = Math.log10(freq / MIN_FREQ) / Math.log10(MAX_FREQ / MIN_FREQ);
  return padX + ratio * (width - padX * 2);
}

export function dbToY(db: number, height: number, padY: number): number {
  const clamped = Math.max(MIN_DB, Math.min(MAX_DB, db));
  const ratio = (MAX_DB - clamped) / (MAX_DB - MIN_DB);
  return padY + ratio * (height - padY * 2);
}

export function computeCurvePaths(
  bands: readonly PeqBandSpec[],
  width: number,
  height: number,
  padX = 16,
  padY = 18,
  samples = 96,
): {
  linePath: string;
  areaPath: string;
  nodes: Array<{ id: number; x: number; y: number; freqHz: number; gainDb: number }>;
} {
  const points: Array<[number, number]> = [];
  const logMin = Math.log10(MIN_FREQ);
  const logMax = Math.log10(MAX_FREQ);

  for (let i = 0; i <= samples; i++) {
    const t = i / samples;
    const freq = 10 ** (logMin + t * (logMax - logMin));
    let totalDb = 0;
    for (const band of bands) {
      totalDb += biquadGainDbAt(band, freq);
    }
    const x = padX + t * (width - padX * 2);
    const y = dbToY(totalDb, height, padY);
    points.push([x, y]);
  }

  const zeroY = dbToY(0, height, padY);
  const linePath = points
    .map(([x, y], index) => `${index === 0 ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`)
    .join(' ');
  const first = points[0];
  const last = points[points.length - 1];
  const areaPath = `${linePath} L${last[0].toFixed(1)},${zeroY.toFixed(1)} L${first[0].toFixed(1)},${zeroY.toFixed(1)} Z`;

  const nodes = bands.map((band) => {
    let totalDb = 0;
    for (const item of bands) {
      totalDb += biquadGainDbAt(item, band.freqHz);
    }
    return {
      id: band.id,
      x: freqToX(band.freqHz, width, padX),
      y: dbToY(totalDb, height, padY),
      freqHz: band.freqHz,
      gainDb: band.gainDb,
    };
  });

  return { linePath, areaPath, nodes };
}

/**
 * 采样指定归一化位置 t ∈ [0, 1] 对应的频响曲线坐标，用于驱动沿曲线滑移的共振光珠。
 */
export function sampleCurvePoint(
  bands: readonly PeqBandSpec[],
  t: number,
  width: number,
  height: number,
  padX = 16,
  padY = 18,
): { x: number; y: number } {
  const clampedT = Math.max(0, Math.min(1, t));
  const logMin = Math.log10(MIN_FREQ);
  const logMax = Math.log10(MAX_FREQ);
  const freq = 10 ** (logMin + clampedT * (logMax - logMin));
  let totalDb = 0;
  for (const band of bands) {
    totalDb += biquadGainDbAt(band, freq);
  }
  return {
    x: padX + clampedT * (width - padX * 2),
    y: dbToY(totalDb, height, padY),
  };
}
