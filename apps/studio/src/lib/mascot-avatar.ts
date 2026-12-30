import { MAX_CUSTOM_AVATAR_BYTES } from './constants';
import type { AvatarErrorCode } from './types';

export const VALID_AVATAR_DATA_URL =
  /^data:image\/(png|jpeg|jpg|webp|svg\+xml);base64,[A-Za-z0-9+/=\s]+$/i;

export const MASCOT_AVATAR_MAX_DIMENSION = 512;

const SUPPORTED_AVATAR_MIME_TYPES = new Set<string>([
  'image/png',
  'image/webp',
  'image/jpeg',
  'image/jpg',
  'image/svg+xml',
]);

const RASTER_AVATAR_MIME_TYPES = new Set<string>([
  'image/png',
  'image/webp',
  'image/jpeg',
  'image/jpg',
]);

export type AvatarProcessResult =
  { ok: true; dataUrl: string } | { ok: false; errorCode: AvatarErrorCode };

export function isValidAvatarDataUrl(value: unknown): value is string {
  return typeof value === 'string' && VALID_AVATAR_DATA_URL.test(value);
}

function readBlobAsDataUrl(blob: Blob): Promise<string | null> {
  return new Promise((resolve) => {
    const reader = new FileReader();
    reader.onload = () => {
      resolve(typeof reader.result === 'string' ? reader.result : null);
    };
    reader.onerror = () => {
      resolve(null);
    };
    reader.readAsDataURL(blob);
  });
}

function loadHtmlImage(src: string): Promise<HTMLImageElement | null> {
  if (typeof Image === 'undefined') return Promise.resolve(null);
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = src;
  });
}

function resolveTargetAvatarSize(
  naturalWidth: number,
  naturalHeight: number,
): { targetWidth: number; targetHeight: number } | null {
  if (naturalWidth <= 0 || naturalHeight <= 0) return null;
  const maxSide = Math.max(naturalWidth, naturalHeight);
  if (maxSide <= MASCOT_AVATAR_MAX_DIMENSION) return null;
  const scale = MASCOT_AVATAR_MAX_DIMENSION / maxSide;
  return {
    targetWidth: Math.max(1, Math.round(naturalWidth * scale)),
    targetHeight: Math.max(1, Math.round(naturalHeight * scale)),
  };
}

/**
 * 优先走浏览器原生硬件编解码路径（`createImageBitmap` + `OffscreenCanvas.convertToBlob`），
 * 零主线程同步 `canvas.toDataURL` 编码停顿；缺失原生能力时自动回退至 DOM Canvas 路径。
 */
async function tryDownscaleWithBitmapAndOffscreen(
  file: Blob,
  mimeType: string,
): Promise<string | null> {
  if (
    !RASTER_AVATAR_MIME_TYPES.has(mimeType) ||
    typeof createImageBitmap !== 'function' ||
    typeof OffscreenCanvas === 'undefined'
  ) {
    return null;
  }

  let bitmap: ImageBitmap | null = null;
  try {
    bitmap = await createImageBitmap(file);
    const target = resolveTargetAvatarSize(bitmap.width, bitmap.height);
    if (!target) return null;

    const offscreen = new OffscreenCanvas(target.targetWidth, target.targetHeight);
    const ctx = offscreen.getContext('2d');
    if (!ctx) return null;

    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(bitmap, 0, 0, target.targetWidth, target.targetHeight);

    const outputMime =
      mimeType === 'image/jpeg' || mimeType === 'image/jpg' ? 'image/jpeg' : 'image/webp';
    const quality = outputMime === 'image/jpeg' ? 0.9 : 0.92;

    const encodeCandidate = async (type: string, q?: number): Promise<string | null> => {
      try {
        const blob = await offscreen.convertToBlob(
          q !== undefined ? { type, quality: q } : { type },
        );
        if (blob.size >= file.size) return null;
        const encoded = await readBlobAsDataUrl(blob);
        return encoded && isValidAvatarDataUrl(encoded) ? encoded : null;
      } catch {
        return null;
      }
    };

    const primary = await encodeCandidate(outputMime, quality);
    if (primary) return primary;
    if (outputMime === 'image/webp') {
      return await encodeCandidate('image/png');
    }
    return null;
  } catch {
    return null;
  } finally {
    bitmap?.close?.();
  }
}

/**
 * 浏览器侧无失真缩放较大位图（最大边 512px），保留 PNG/WebP 透明度并降低二进制资产体积与传输开销。
 * 若运行环境不支持 Canvas 或压缩后反而更大，则安全回退到已校验的原图 Data URL。
 */
async function downscaleRasterAvatarFallback(dataUrl: string, mimeType: string): Promise<string> {
  if (typeof document === 'undefined' || !RASTER_AVATAR_MIME_TYPES.has(mimeType)) {
    return dataUrl;
  }
  const img = await loadHtmlImage(dataUrl);
  if (!img) return dataUrl;

  const naturalWidth = img.naturalWidth || img.width;
  const naturalHeight = img.naturalHeight || img.height;
  const target = resolveTargetAvatarSize(naturalWidth, naturalHeight);
  if (!target) {
    return dataUrl;
  }

  const canvas = document.createElement('canvas');
  canvas.width = target.targetWidth;
  canvas.height = target.targetHeight;
  const ctx = canvas.getContext('2d');
  if (!ctx) return dataUrl;

  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(img, 0, 0, target.targetWidth, target.targetHeight);

  const outputMime =
    mimeType === 'image/jpeg' || mimeType === 'image/jpg' ? 'image/jpeg' : 'image/webp';
  const quality = outputMime === 'image/jpeg' ? 0.9 : 0.92;
  try {
    if (typeof canvas.toBlob === 'function') {
      const toBlobAsync = (type: string, q?: number): Promise<Blob | null> =>
        new Promise((resolve) => {
          canvas.toBlob((blob) => resolve(blob), type, q);
        });
      const blob = await toBlobAsync(outputMime, quality);
      if (blob) {
        const candidate = await readBlobAsDataUrl(blob);
        if (candidate && isValidAvatarDataUrl(candidate) && candidate.length < dataUrl.length) {
          return candidate;
        }
      }
      if (outputMime === 'image/webp') {
        const pngBlob = await toBlobAsync('image/png');
        if (pngBlob) {
          const pngCandidate = await readBlobAsDataUrl(pngBlob);
          if (
            pngCandidate &&
            isValidAvatarDataUrl(pngCandidate) &&
            pngCandidate.length < dataUrl.length
          ) {
            return pngCandidate;
          }
        }
      }
    }

    const candidate = canvas.toDataURL(outputMime, quality);
    if (isValidAvatarDataUrl(candidate) && candidate.length < dataUrl.length) {
      return candidate;
    }
    if (outputMime === 'image/webp') {
      const pngFallback = canvas.toDataURL('image/png');
      if (isValidAvatarDataUrl(pngFallback) && pngFallback.length < dataUrl.length) {
        return pngFallback;
      }
    }
  } catch {
    return dataUrl;
  }

  return dataUrl;
}

export async function processAvatarFile(file: File): Promise<AvatarProcessResult> {
  const mime = file.type.toLowerCase();
  if (!mime.startsWith('image/') || !SUPPORTED_AVATAR_MIME_TYPES.has(mime)) {
    return { ok: false, errorCode: 'invalid_file_type' };
  }
  if (file.size > MAX_CUSTOM_AVATAR_BYTES) {
    return { ok: false, errorCode: 'file_too_large' };
  }

  const hardwareOptimized = await tryDownscaleWithBitmapAndOffscreen(file, mime);
  if (hardwareOptimized) {
    return { ok: true, dataUrl: hardwareOptimized };
  }

  const rawDataUrl = await readBlobAsDataUrl(file);
  if (rawDataUrl === null) {
    return { ok: false, errorCode: 'read_failed' };
  }
  if (!isValidAvatarDataUrl(rawDataUrl)) {
    return { ok: false, errorCode: 'invalid_data_url' };
  }

  const optimized = await downscaleRasterAvatarFallback(rawDataUrl, mime);
  return { ok: true, dataUrl: optimized };
}

export async function handleAvatarFileInputEvent(
  event: Event,
  onSuccess: (dataUrl: string) => void,
  onError: (code: AvatarErrorCode) => void,
): Promise<void> {
  const input = event.currentTarget as HTMLInputElement | null;
  const file = input?.files?.[0];
  if (input) {
    input.value = '';
  }
  if (!file) return;

  const result = await processAvatarFile(file);
  if (result.ok) {
    onSuccess(result.dataUrl);
  } else {
    onError(result.errorCode);
  }
}
