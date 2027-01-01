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

export interface MeasuredSegmentRect {
  x: number;
  y: number;
  w: number;
  h: number;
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
