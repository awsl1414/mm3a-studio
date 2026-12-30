import type { GlassIntensity, GlassSurfaceMode } from './types';

export type OpticalLensVariant = 'capsule' | 'loupe';

export interface DisplacementMapSpec {
  width: number;
  height: number;
  /** 胶囊/超椭圆圆角半径（px）；超过短边一半时自动钳位为完整胶囊。 */
  cornerRadius: number;
  /** 外围折射倒角占短边半径的比例（默认 0.34，保证中心 ~65% 平坦零模糊）。 */
  bevelRatio?: number;
  /** 中心至边缘的柔和凸透镜微放大因子（静止 0，滑动/透镜 0.04~0.14）。 */
  lensMagnify?: number;
}

export interface DisplacementFieldResult {
  width: number;
  height: number;
  /** 长度为 width * height * 4 的 sRGB RGBA 字节（R=dx, G=dy, B=128, A=255）。 */
  data: Uint8ClampedArray;
}

export interface CachedDisplacementMap {
  key: string;
  width: number;
  height: number;
  dataUrl: string;
  fromCache: boolean;
}

export interface OpticalFilterParams {
  enabled: boolean;
  /** 静息态与柔和/均衡档走单通道 1-pass；滑动/拖动、通透档或光学预览启用 3-pass RGB 微色散。 */
  useRgbDispersion: boolean;
  scaleBase: number;
  scaleR: number;
  scaleG: number;
  scaleB: number;
  magnification: number;
  rimBrightness: number;
}

export const MAX_OPTICS_CACHE_SIZE = 24;
export const DEFAULT_BEVEL_RATIO = 0.34;

// 1x1 中性 sRGB 位移贴图（R=128, G=128, B=128, A=255），供无 Canvas 环境安全回退。
export const NEUTRAL_DISPLACEMENT_PNG_DATA_URL =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mOYOXPmfwAFoQKqJ9W92QAAAABJRU5ErkJggg==';

const opticsCache = new Map<string, { width: number; height: number; dataUrl: string }>();

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, value));
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  if (edge0 === edge1) return x < edge0 ? 0 : 1;
  const t = clamp((x - edge0) / (edge1 - edge0), 0, 1);
  return t * t * (3 - 2 * t);
}

/**
 * 超椭圆/胶囊有向距离场（SDF）：内部为负、边缘为 0、外部为正。
 */
export function capsuleSdf(
  x: number,
  y: number,
  width: number,
  height: number,
  cornerRadius: number,
): number {
  const hw = width * 0.5;
  const hh = height * 0.5;
  const r = clamp(cornerRadius, 0, Math.min(hw, hh));
  const bx = Math.max(hw - r, 0);
  const by = Math.max(hh - r, 0);
  const px = x - hw;
  const py = y - hh;
  const qx = Math.max(Math.abs(px) - bx, 0);
  const qy = Math.max(Math.abs(py) - by, 0);
  const outside = Math.hypot(qx, qy);
  const inside = Math.min(Math.max(Math.abs(px) - bx, Math.abs(py) - by), 0);
  return outside + inside - r;
}

/**
 * 基于四次凸面剖面 h(t) = sqrt(1 - (1 - t)^4) 计算高精度法线位移场。
 *
 * 物理保证：
 * - 中心 ~65%（t >= 1）在 lensMagnify === 0 时严格输出 R=128, G=128（零位移、文字 100% 锐利）；
 * - 外围 25%–35% 倒角带按 Snell 曲面法线平滑折弯，无硬折痕。
 */
export function computeDisplacementField(spec: DisplacementMapSpec): DisplacementFieldResult {
  const width = Math.max(8, Math.round(spec.width));
  const height = Math.max(8, Math.round(spec.height));
  const minHalf = Math.min(width, height) * 0.5;
  const cornerRadius = clamp(spec.cornerRadius, 0, minHalf);
  const bevelRatio = clamp(spec.bevelRatio ?? DEFAULT_BEVEL_RATIO, 0.12, 0.45);
  const bevelWidth = Math.max(1.5, minHalf * bevelRatio);
  const lensMagnify = clamp(spec.lensMagnify ?? 0, 0, 0.2);

  const data = new Uint8ClampedArray(width * height * 4);
  const hw = width * 0.5;
  const hh = height * 0.5;
  const eps = 0.5;

  for (let py = 0; py < height; py += 1) {
    const cy = py + 0.5;
    for (let px = 0; px < width; px += 1) {
      const cx = px + 0.5;
      const d = capsuleSdf(cx, cy, width, height, cornerRadius);
      const offset = (py * width + px) * 4;

      if (d >= 0) {
        data[offset] = 128;
        data[offset + 1] = 128;
        data[offset + 2] = 128;
        data[offset + 3] = 255;
        continue;
      }

      const t = clamp(-d / bevelWidth, 0, 1);
      let dx = 0;
      let dy = 0;

      if (t < 1) {
        // 中央差分求连续 SDF 外法线，避免圆角拼接点数值奇异。
        const gx =
          capsuleSdf(cx + eps, cy, width, height, cornerRadius) -
          capsuleSdf(cx - eps, cy, width, height, cornerRadius);
        const gy =
          capsuleSdf(cx, cy + eps, width, height, cornerRadius) -
          capsuleSdf(cx, cy - eps, width, height, cornerRadius);
        const gLen = Math.hypot(gx, gy);
        if (gLen > 1e-5) {
          const nx = gx / gLen;
          const ny = gy / gLen;
          const oneMinusT = 1 - t;
          const quartic = Math.max(1 - oneMinusT * oneMinusT * oneMinusT * oneMinusT, 1e-4);
          const slope = (2 * oneMinusT * oneMinusT * oneMinusT) / Math.sqrt(quartic);
          const rimEnvelope = smoothstep(1, 0, t);
          const magnitude = Math.min(slope * 0.46, 1.0) * rimEnvelope;
          dx -= nx * magnitude;
          dy -= ny * magnitude;
        }
      }

      if (lensMagnify > 0) {
        const normX = (cx - hw) / Math.max(hw, 1);
        const normY = (cy - hh) / Math.max(hh, 1);
        // 中心 50% 保持极低形变以保文字锐度，靠外平滑增强凸透镜拉展。
        const radial = Math.min(1, Math.hypot(normX, normY));
        const domeWeight = smoothstep(0.18, 0.95, radial);
        dx -= normX * lensMagnify * domeWeight;
        dy -= normY * lensMagnify * domeWeight;
      }

      data[offset] = Math.round(128 + 127 * clamp(dx, -1, 1));
      data[offset + 1] = Math.round(128 + 127 * clamp(dy, -1, 1));
      data[offset + 2] = 128;
      data[offset + 3] = 255;
    }
  }

  return { width, height, data };
}

/**
 * 将任意控件尺寸量化到紧凑离屏纹理桶（单张 PNG < 4 KB，构建耗时 < 2 ms）。
 */
export function quantizeOpticsSpec(spec: DisplacementMapSpec): {
  key: string;
  texWidth: number;
  texHeight: number;
  texRadius: number;
  bevelRatio: number;
  lensMagnify: number;
} {
  const safeW = clamp(Math.round(spec.width), 32, 640);
  const safeH = clamp(Math.round(spec.height), 20, 320);
  const bucketW = Math.max(32, Math.round(safeW / 16) * 16);
  const bucketH = Math.max(20, Math.round(safeH / 8) * 8);

  const maxTexDim = 160;
  const scale = Math.min(1, maxTexDim / Math.max(bucketW, bucketH));
  const texWidth = Math.max(24, Math.round(bucketW * scale));
  const texHeight = Math.max(16, Math.round(bucketH * scale));
  const rawRadius = clamp(spec.cornerRadius, 0, Math.min(bucketW, bucketH) * 0.5);
  const bucketRadius = Math.round(rawRadius / 4) * 4;
  const texRadius = Math.min(Math.min(texWidth, texHeight) * 0.5, bucketRadius * scale);
  const bevelRatio =
    Math.round(clamp(spec.bevelRatio ?? DEFAULT_BEVEL_RATIO, 0.12, 0.45) * 100) / 100;
  const lensMagnify = Math.round(clamp(spec.lensMagnify ?? 0, 0, 0.2) * 100) / 100;

  const key = `${texWidth}x${texHeight}:r${texRadius.toFixed(1)}:b${bevelRatio.toFixed(2)}:m${lensMagnify.toFixed(2)}`;
  return { key, texWidth, texHeight, texRadius, bevelRatio, lensMagnify };
}

function encodeFieldToPngDataUrl(field: DisplacementFieldResult): string {
  if (typeof document === 'undefined') {
    return NEUTRAL_DISPLACEMENT_PNG_DATA_URL;
  }
  try {
    const canvas = document.createElement('canvas');
    canvas.width = field.width;
    canvas.height = field.height;
    const ctx = canvas.getContext('2d');
    if (!ctx) {
      return NEUTRAL_DISPLACEMENT_PNG_DATA_URL;
    }
    const imageData = ctx.createImageData(field.width, field.height);
    imageData.data.set(field.data);
    ctx.putImageData(imageData, 0, 0);
    const url = canvas.toDataURL('image/png');
    return url.startsWith('data:image/png') ? url : NEUTRAL_DISPLACEMENT_PNG_DATA_URL;
  } catch {
    return NEUTRAL_DISPLACEMENT_PNG_DATA_URL;
  }
}

/**
 * 获取或生成带 LRU 缓存（<= 24 张）的 Canvas PNG 位移贴图 Data URL。
 */
export function getDisplacementMapDataUrl(spec: DisplacementMapSpec): CachedDisplacementMap {
  const q = quantizeOpticsSpec(spec);
  const existing = opticsCache.get(q.key);
  if (existing) {
    // 刷新 LRU 热度顺序
    opticsCache.delete(q.key);
    opticsCache.set(q.key, existing);
    return {
      key: q.key,
      width: existing.width,
      height: existing.height,
      dataUrl: existing.dataUrl,
      fromCache: true,
    };
  }

  const field = computeDisplacementField({
    width: q.texWidth,
    height: q.texHeight,
    cornerRadius: q.texRadius,
    bevelRatio: q.bevelRatio,
    lensMagnify: q.lensMagnify,
  });
  const dataUrl = encodeFieldToPngDataUrl(field);

  if (opticsCache.size >= MAX_OPTICS_CACHE_SIZE) {
    const oldestKey = opticsCache.keys().next().value;
    if (oldestKey !== undefined) {
      opticsCache.delete(oldestKey);
    }
  }
  opticsCache.set(q.key, { width: field.width, height: field.height, dataUrl });

  return {
    key: q.key,
    width: field.width,
    height: field.height,
    dataUrl,
    fromCache: false,
  };
}

export function getOpticsCacheSize(): number {
  return opticsCache.size;
}

export function clearOpticsCache(): void {
  opticsCache.clear();
}

/**
 * 根据材质模式、三档强度、瞬时运动度与透镜用途推导折射位移尺度与 RGB 色散开关。
 *
 * - 静息态（subtle/balanced）：1-pass 低幅边缘折射，保证文字 100% 锐利零开销；
 * - 滑动/拖动或 vivid / loupe：3-pass 微妙 RGB 棱镜色散（R=1.08x, G=1.00x, B=0.92x）。
 */
export function resolveOpticalFilterParams(options: {
  mode: GlassSurfaceMode;
  intensity: GlassIntensity;
  motion?: number;
  variant?: OpticalLensVariant;
  reducedMotion?: boolean;
}): OpticalFilterParams {
  const { mode, intensity, variant = 'capsule', reducedMotion = false } = options;
  const motion = clamp(options.motion ?? 0, 0, 1);

  if (mode !== 'liquid' || reducedMotion) {
    return {
      enabled: false,
      useRgbDispersion: false,
      scaleBase: 0,
      scaleR: 0,
      scaleG: 0,
      scaleB: 0,
      magnification: 1,
      rimBrightness: 1,
    };
  }

  const intensityMultiplier = intensity === 'subtle' ? 0.62 : intensity === 'vivid' ? 1.38 : 1.0;
  const capsuleMultiplier = intensity === 'subtle' ? 0.87 : intensity === 'vivid' ? 1.13 : 1.0;

  let scaleBase: number;
  let magnification: number;

  if (variant === 'loupe') {
    scaleBase = (13.5 + motion * 6.5) * intensityMultiplier;
    magnification = 1 + (0.025 + motion * 0.03) * intensityMultiplier;
  } else {
    // 胶囊滑块：静止时轻微边缘折弯（中心文字 100% 锐利），
    // 滑动/拖动升至 20..26 强液滴折射弯曲 + 1.09..1.13x 凸透镜放大（复刻 Apple 液滴滑移）。
    scaleBase = (4.5 + motion * 18.5) * capsuleMultiplier;
    magnification = 1 + motion * 0.11;
  }

  const useRgbDispersion = variant === 'loupe' || intensity === 'vivid' || motion >= 0.08;

  const roundedBase = Math.round(scaleBase * 100) / 100;
  return {
    enabled: true,
    useRgbDispersion,
    scaleBase: roundedBase,
    scaleR: Math.round(roundedBase * 1.14 * 100) / 100,
    scaleG: roundedBase,
    scaleB: Math.round(roundedBase * 0.86 * 100) / 100,
    magnification: Math.round(magnification * 1000) / 1000,
    rimBrightness: Math.round((1 + motion * 0.42 * capsuleMultiplier) * 100) / 100,
  };
}
