import type { DropletTelemetrySnapshot, OpticalEngineKind } from '../liquid-glass';
import { computeProximityLensBoost, type DropletMotionProfile } from '../spring-physics';
import type { SegmentItemLike, SegmentItemRect } from './segment-pointer-session';

export interface ThumbDomTransformInput {
  thumbEl: HTMLDivElement;
  baseW: number;
  baseH: number;
  curX: number;
  curY: number;
  curW: number;
  curH: number;
  scaleX: number;
  scaleY: number;
  floatY?: number;
  wasSizeOverridden: boolean;
}

export interface ThumbDomTransformResult {
  transform: string;
  sizeOverridden: boolean;
}

const NON_ISOTROPIC_SPAN_TOLERANCE = 0.2;

/**
 * 计算滑移胶囊/选中框的 GPU transform，并在跨不等宽/多行槽位过渡时直写宽高，
 * 避免非等比 `scale(sx, sy)` 拉伸 `border-radius` 产生椭圆畸变；等宽控件保持零布局写入。
 */
export function resolveThumbDomTransform(input: ThumbDomTransformInput): ThumbDomTransformResult {
  const safeBaseW = input.baseW > 0 ? input.baseW : Math.max(1, input.curW);
  const safeBaseH = input.baseH > 0 ? input.baseH : Math.max(1, input.curH);
  const spanRatioX = safeBaseW > 0 ? input.curW / safeBaseW : 1;
  const spanRatioY = safeBaseH > 0 ? input.curH / safeBaseH : 1;
  const needsDirectSize =
    Math.abs(spanRatioX - 1) > NON_ISOTROPIC_SPAN_TOLERANCE ||
    Math.abs(spanRatioY - 1) > NON_ISOTROPIC_SPAN_TOLERANCE;

  const visW = input.curW * input.scaleX;
  const visH = input.curH * input.scaleY;
  const visX = input.curX + (input.curW - visW) * 0.5;
  const visY = input.curY + (input.curH - visH) * 0.5 + (input.floatY ?? 0);

  let effScaleX: number;
  let effScaleY: number;
  let sizeOverridden = input.wasSizeOverridden;

  if (needsDirectSize) {
    input.thumbEl.style.width = `${Math.max(1, input.curW).toFixed(2)}px`;
    input.thumbEl.style.height = `${Math.max(1, input.curH).toFixed(2)}px`;
    sizeOverridden = true;
    effScaleX = input.scaleX;
    effScaleY = input.scaleY;
  } else {
    if (sizeOverridden) {
      input.thumbEl.style.width = `${safeBaseW}px`;
      input.thumbEl.style.height = `${safeBaseH}px`;
      sizeOverridden = false;
    }
    effScaleX = safeBaseW > 0 ? visW / safeBaseW : 1;
    effScaleY = safeBaseH > 0 ? visH / safeBaseH : 1;
  }

  const transform =
    Math.abs(effScaleX - 1) < 0.0005 && Math.abs(effScaleY - 1) < 0.0005
      ? `translate3d(${visX.toFixed(2)}px, ${visY.toFixed(2)}px, 0)`
      : `translate3d(${visX.toFixed(2)}px, ${visY.toFixed(2)}px, 0) scale(${effScaleX.toFixed(4)}, ${effScaleY.toFixed(4)})`;

  return { transform, sizeOverridden };
}

export interface ThumbDomSyncCache {
  lastSyncedThumbEl: HTMLDivElement | null;
  thumbSizeOverridden: boolean;
  lastThumbTransform: string;
  lastThumbOpacity: string;
  lastFallbackLightX: string;
  lastFallbackMotion: string;
}

export function createThumbDomSyncCache(): ThumbDomSyncCache {
  return {
    lastSyncedThumbEl: null,
    thumbSizeOverridden: false,
    lastThumbTransform: '',
    lastThumbOpacity: '',
    lastFallbackLightX: '',
    lastFallbackMotion: '',
  };
}

export function syncSegmentThumbDom(
  cache: ThumbDomSyncCache,
  thumbEl: HTMLDivElement | null | undefined,
  params: {
    baseW: number;
    baseH: number;
    curX: number;
    curY: number;
    curW: number;
    curH: number;
    scaleX: number;
    scaleY: number;
    thumbOpacity: number;
    isFallbackLensLive: boolean;
    lightShiftPct: number;
    motionEnergy: number;
  },
): void {
  if (!thumbEl) return;
  if (thumbEl !== cache.lastSyncedThumbEl) {
    cache.lastSyncedThumbEl = thumbEl;
    cache.thumbSizeOverridden = false;
    cache.lastThumbTransform = '';
    cache.lastThumbOpacity = '';
    cache.lastFallbackLightX = '';
    cache.lastFallbackMotion = '';
  }
  const synced = resolveThumbDomTransform({
    thumbEl,
    baseW: params.baseW,
    baseH: params.baseH,
    curX: params.curX,
    curY: params.curY,
    curW: params.curW,
    curH: params.curH,
    scaleX: params.scaleX,
    scaleY: params.scaleY,
    wasSizeOverridden: cache.thumbSizeOverridden,
  });
  cache.thumbSizeOverridden = synced.sizeOverridden;
  if (synced.transform !== cache.lastThumbTransform) {
    cache.lastThumbTransform = synced.transform;
    thumbEl.style.transform = synced.transform;
  }
  const nextOpacity = params.thumbOpacity < 0.999 ? params.thumbOpacity.toFixed(3) : '';
  if (nextOpacity !== cache.lastThumbOpacity) {
    cache.lastThumbOpacity = nextOpacity;
    thumbEl.style.opacity = nextOpacity;
  }
  if (params.isFallbackLensLive) {
    const nextLight = `${params.lightShiftPct.toFixed(1)}%`;
    if (nextLight !== cache.lastFallbackLightX) {
      cache.lastFallbackLightX = nextLight;
      thumbEl.style.setProperty('--lg-seg-light-x', nextLight);
    }
    const nextMotion = params.motionEnergy.toFixed(3);
    if (nextMotion !== cache.lastFallbackMotion) {
      cache.lastFallbackMotion = nextMotion;
      thumbEl.style.setProperty('--lg-seg-motion', nextMotion);
    }
  }
}

export interface TrackDatasetCache {
  opticalEngine: string;
  glActive: string;
  glCovering: string;
  dropletAlpha: string;
  dropletScaleX: string;
  dropletScaleY: string;
  dispersionGain: string;
  jellyEnergy: string;
}

export function createTrackDatasetCache(): TrackDatasetCache {
  return {
    opticalEngine: '',
    glActive: '',
    glCovering: '',
    dropletAlpha: '',
    dropletScaleX: '',
    dropletScaleY: '',
    dispersionGain: '',
    jellyEnergy: '',
  };
}

export function syncTrackCoveringDataset(
  cache: TrackDatasetCache,
  trackEl: HTMLElement | null,
  covering: boolean,
): void {
  if (!trackEl) return;
  const val = covering ? '1' : '0';
  if (cache.glCovering !== val) {
    cache.glCovering = val;
    trackEl.dataset.glCovering = val;
  }
}

export function syncTrackTelemetryDataset(
  cache: TrackDatasetCache,
  trackEl: HTMLElement | null,
  hasLiquidOptics: boolean,
  telemetry: DropletTelemetrySnapshot,
): void {
  if (!trackEl) return;
  const nextEngine: OpticalEngineKind = hasLiquidOptics ? telemetry.engine : 'css-fallback';
  const pairs: Array<[keyof TrackDatasetCache, string]> = [
    ['opticalEngine', nextEngine],
    ['glActive', telemetry.glActive ? '1' : '0'],
    ['dropletAlpha', telemetry.alpha.toFixed(3)],
    ['dropletScaleX', telemetry.scaleX.toFixed(4)],
    ['dropletScaleY', telemetry.scaleY.toFixed(4)],
    ['dispersionGain', telemetry.dispersionGain.toFixed(3)],
    ['jellyEnergy', telemetry.jellyEnergy.toFixed(3)],
  ];
  for (const [key, val] of pairs) {
    if (cache[key] !== val) {
      cache[key] = val;
      trackEl.dataset[key] = val;
    }
  }
}

export function projectSegmentRenderedItems<T extends string>(params: {
  items: ReadonlyArray<SegmentItemLike<T>>;
  value: T | null;
  previewId: T | null;
  disabled: boolean;
  isFallbackLensLive: boolean;
  orientation: 'horizontal' | 'vertical';
  variant: DropletMotionProfile;
  thumbX: number;
  thumbY: number;
  thumbW: number;
  thumbH: number;
  isDragging: boolean;
  isAnimating: boolean;
  isPressed: boolean;
  flightEnergy: number;
  itemRects: readonly SegmentItemRect[];
}) {
  if (!params.isFallbackLensLive) {
    return params.items.map((entry, idx) => ({
      entry,
      idx,
      isActive: params.value !== null && entry.id === params.value,
      isPreview: params.previewId === entry.id,
      isItemDisabled: params.disabled || Boolean(entry.disabled),
      itemLensScale: 1,
      itemLensBrightness: 1,
    }));
  }

  const maxScaleDelta = params.variant === 'dock' ? 0.1 : 0.055;
  const thumbCenter =
    params.orientation === 'horizontal'
      ? params.thumbX + params.thumbW * 0.5
      : params.thumbY + params.thumbH * 0.5;
  const thumbSpan = params.orientation === 'horizontal' ? params.thumbW : params.thumbH;
  const activeEnergy = params.isDragging
    ? 1
    : params.isAnimating
      ? Math.max(0.28, params.flightEnergy)
      : params.isPressed
        ? 0.72
        : 0;

  return params.items.map((entry, idx) => {
    const rect = params.itemRects[idx];
    const boost =
      rect && rect.w > 0 && rect.h > 0
        ? computeProximityLensBoost(
            params.orientation === 'horizontal' ? rect.x + rect.w * 0.5 : rect.y + rect.h * 0.5,
            thumbCenter,
            thumbSpan,
            activeEnergy,
            maxScaleDelta,
            0.1,
          )
        : { scale: 1, brightness: 1 };
    return {
      entry,
      idx,
      isActive: params.value !== null && entry.id === params.value,
      isPreview: params.previewId === entry.id,
      isItemDisabled: params.disabled || Boolean(entry.disabled),
      itemLensScale: boost.scale,
      itemLensBrightness: boost.brightness,
    };
  });
}

export interface MeasuredSegmentRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface ConcentricSegmentRadius {
  isPill: boolean;
  paddingCss?: string;
  trackRadiusCss?: string;
  thumbRadiusCss?: string;
}

/** 统一解析分段轨道与胶囊的同心圆角与内边距 CSS 变量，保持组件 `<script>` 精简。 */
export function resolveConcentricSegmentRadius(params: {
  rootClass: string;
  trackClass: string;
  layout: 'equal' | 'fit' | 'wrap';
  shape?: 'rect' | 'pill';
  variant: DropletMotionProfile;
  orientation: 'horizontal' | 'vertical';
  bare: boolean;
}): ConcentricSegmentRadius {
  const combined = `${params.rootClass} ${params.trackClass}`;
  const hasTrackVar = /--lg-seg-track-radius\s*:/.test(combined);
  const hasThumbVar = /--lg-seg-thumb-radius\s*:/.test(combined);
  const hasPaddingVar = /--lg-seg-track-padding\s*:/.test(combined);
  const hasExplicitRectRadius =
    combined.includes('rounded-[var(--studio-radius-') ||
    (hasTrackVar && !/--lg-seg-track-radius\s*:\s*9999px/.test(combined));
  const isPill =
    params.layout !== 'wrap' &&
    params.shape !== 'rect' &&
    (params.shape === 'pill' ||
      params.variant === 'dock' ||
      /(?:^|\s)rounded-full(?:\s|$)/.test(combined) ||
      /--lg-seg-track-radius\s*:\s*9999px/.test(combined) ||
      /--lg-seg-thumb-radius\s*:\s*9999px/.test(combined) ||
      (params.orientation === 'horizontal' && !hasExplicitRectRadius));

  let paddingCss: string | undefined;
  if (!hasPaddingVar) {
    if (params.bare) paddingCss = '0px';
    else if (/(?:^|\s)p-0\.5(?:\s|$)/.test(combined)) paddingCss = '2px';
    else if (/(?:^|\s)p-\[3px\](?:\s|$)/.test(combined)) paddingCss = '3px';
    else if (/(?:^|\s)p-1(?:\s|$)/.test(combined)) paddingCss = '4px';
    else if (/(?:^|\s)p-1\.5(?:\s|$)/.test(combined)) paddingCss = '6px';
    else if (/(?:^|\s)p-2(?:\s|$)/.test(combined)) paddingCss = '8px';
  }

  let trackRadiusCss: string | undefined;
  if (!hasTrackVar) {
    if (isPill) trackRadiusCss = '9999px';
    else if (combined.includes('rounded-[var(--studio-radius-control)]'))
      trackRadiusCss = 'var(--studio-radius-control)';
    else if (combined.includes('rounded-[var(--studio-radius-card)]'))
      trackRadiusCss = 'var(--studio-radius-card)';
    else if (combined.includes('rounded-[var(--studio-radius-inner)]'))
      trackRadiusCss = 'var(--studio-radius-inner)';
    else if (combined.includes('rounded-[var(--studio-radius-segment)]'))
      trackRadiusCss = 'var(--studio-radius-segment)';
  }

  const thumbRadiusCss = !hasThumbVar && isPill ? '9999px' : undefined;
  return { isPill, paddingCss, trackRadiusCss, thumbRadiusCss };
}

export function resolveSegmentLayoutClass(params: {
  rootClass: string;
  trackClass: string;
  orientation: 'horizontal' | 'vertical';
  layout: 'equal' | 'fit' | 'wrap';
}): string {
  const hasCustomGap = /(?:^|\s)gap-/.test(`${params.rootClass} ${params.trackClass}`);
  const gap = hasCustomGap ? '' : ' gap-1';
  if (params.orientation === 'vertical') return `flex flex-col${gap}`;
  if (params.layout === 'fit') return `inline-flex items-center${gap}`;
  if (params.layout === 'wrap') return `flex flex-wrap items-center${gap}`;
  return `grid grid-flow-col auto-cols-fr${gap}`;
}

/**
 * 以轨道 padding-box（扣除 `clientLeft`/`clientTop` 边框）为原点测量各按钮槽位矩形，
 * 与 `position: absolute; top: 0; left: 0` 的 `.lg-seg-thumb` / `.lg-seg-hover-pill` 严格对齐。
 */
export function measureSegmentTrackRects(
  trackEl: HTMLElement,
  itemCount: number,
  buttonEls: ReadonlyArray<HTMLButtonElement | null>,
): { trackW: number; trackH: number; rects: MeasuredSegmentRect[] } | null {
  const trackBox = trackEl.getBoundingClientRect();
  if (trackBox.width <= 0 || trackBox.height <= 0) return null;

  const originLeft = trackBox.left + (trackEl.clientLeft || 0);
  const originTop = trackBox.top + (trackEl.clientTop || 0);
  const rects: MeasuredSegmentRect[] = [];
  for (let i = 0; i < itemCount; i += 1) {
    const btn = buttonEls[i];
    if (!btn) {
      rects.push({ x: 0, y: 0, w: 0, h: 0 });
      continue;
    }
    const box = btn.getBoundingClientRect();
    const rawScale = Number(btn.dataset.lensScale || '1');
    const appliedScale = Number.isFinite(rawScale) && rawScale > 0.5 ? rawScale : 1;
    const unscaledW = box.width / appliedScale;
    const unscaledH = box.height / appliedScale;
    rects.push({
      x: box.left - originLeft + (box.width - unscaledW) * 0.5,
      y: box.top - originTop + (box.height - unscaledH) * 0.5,
      w: unscaledW,
      h: unscaledH,
    });
  }
  return { trackW: trackBox.width, trackH: trackBox.height, rects };
}
