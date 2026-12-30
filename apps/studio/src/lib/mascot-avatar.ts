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

function readFileAsDataUrl(file: File): Promise<string | null> {
  return new Promise((resolve) => {
    const reader = new FileReader();
    reader.onload = () => {
      resolve(typeof reader.result === 'string' ? reader.result : null);
    };
    reader.onerror = () => {
      resolve(null);
    };
    reader.readAsDataURL(file);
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

/**
 * 浏览器侧无失真缩放较大位图（最大边 512px），保留 PNG/WebP 透明度并显著降低 localStorage 占用。
 * 若运行环境不支持 Canvas 或压缩后反而更大，则安全回退到已校验的原图 Data URL。
 */
async function downscaleRasterAvatarIfNeeded(dataUrl: string, mimeType: string): Promise<string> {
  if (typeof document === 'undefined' || !RASTER_AVATAR_MIME_TYPES.has(mimeType)) {
    return dataUrl;
  }
  const img = await loadHtmlImage(dataUrl);
  if (!img) return dataUrl;

  const naturalWidth = img.naturalWidth || img.width;
  const naturalHeight = img.naturalHeight || img.height;
  if (naturalWidth <= 0 || naturalHeight <= 0) {
    return dataUrl;
  }

  const maxSide = Math.max(naturalWidth, naturalHeight);
  if (maxSide <= MASCOT_AVATAR_MAX_DIMENSION) {
    return dataUrl;
  }

  const scale = MASCOT_AVATAR_MAX_DIMENSION / maxSide;
  const targetWidth = Math.max(1, Math.round(naturalWidth * scale));
  const targetHeight = Math.max(1, Math.round(naturalHeight * scale));

  const canvas = document.createElement('canvas');
  canvas.width = targetWidth;
  canvas.height = targetHeight;
  const ctx = canvas.getContext('2d');
  if (!ctx) return dataUrl;

  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(img, 0, 0, targetWidth, targetHeight);

  const outputMime =
    mimeType === 'image/jpeg' || mimeType === 'image/jpg' ? 'image/jpeg' : 'image/webp';
  const quality = outputMime === 'image/jpeg' ? 0.9 : 0.92;
  try {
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

  const rawDataUrl = await readFileAsDataUrl(file);
  if (rawDataUrl === null) {
    return { ok: false, errorCode: 'read_failed' };
  }
  if (!isValidAvatarDataUrl(rawDataUrl)) {
    return { ok: false, errorCode: 'invalid_data_url' };
  }

  const optimized = await downscaleRasterAvatarIfNeeded(rawDataUrl, mime);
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
