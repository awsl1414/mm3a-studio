import { DEFAULT_LOCALE, isStudioLocale, type StudioLocale } from './i18n/types';
import {
  type AppearanceMode,
  type GlassIntensity,
  type GlassSurfaceMode,
  isAppearanceMode,
  type StudioThemeId,
} from './types';

/** 全前端唯一允许写入 `window.localStorage` 的极薄冷启防闪烁键（严控 < 256 B，绝不存放业务真相源）。 */
export const BOOT_HINT_STORAGE_KEY = 'mm3a-studio:boot-hint';

const MAX_BOOT_HINT_BYTES = 256;

export interface BootHintCache {
  theme: StudioThemeId;
  appearanceMode: AppearanceMode;
  locale: StudioLocale;
  glassMode: GlassSurfaceMode;
  glassIntensity: GlassIntensity;
}

const DEFAULT_BOOT_HINT: Readonly<BootHintCache> = {
  theme: 'sakura-sky',
  appearanceMode: 'system',
  locale: DEFAULT_LOCALE,
  glassMode: 'liquid',
  glassIntensity: 'balanced',
};

function isBootThemeId(value: unknown): value is StudioThemeId {
  return value === 'starlight-monitor' || value === 'sakura-sky' || value === 'vdsf-overdrive';
}

function isBootGlassMode(value: unknown): value is GlassSurfaceMode {
  return value === 'off' || value === 'frosted' || value === 'liquid';
}

function isBootGlassIntensity(value: unknown): value is GlassIntensity {
  return value === 'subtle' || value === 'balanced' || value === 'vivid';
}

export function readBootHint(): BootHintCache | null {
  if (typeof window === 'undefined') return null;
  try {
    const raw = window.localStorage.getItem(BOOT_HINT_STORAGE_KEY);
    if (!raw || raw.length > MAX_BOOT_HINT_BYTES) return null;
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return null;
    const rec = parsed as Record<string, unknown>;
    return {
      theme: isBootThemeId(rec.theme) ? rec.theme : DEFAULT_BOOT_HINT.theme,
      appearanceMode: isAppearanceMode(rec.appearanceMode)
        ? rec.appearanceMode
        : DEFAULT_BOOT_HINT.appearanceMode,
      locale: isStudioLocale(rec.locale) ? rec.locale : DEFAULT_BOOT_HINT.locale,
      glassMode: isBootGlassMode(rec.glassMode) ? rec.glassMode : DEFAULT_BOOT_HINT.glassMode,
      glassIntensity: isBootGlassIntensity(rec.glassIntensity)
        ? rec.glassIntensity
        : DEFAULT_BOOT_HINT.glassIntensity,
    };
  } catch {
    return null;
  }
}

export function writeBootHint(patch: Partial<BootHintCache>): void {
  if (typeof window === 'undefined') return;
  try {
    const current = readBootHint() ?? DEFAULT_BOOT_HINT;
    const next: BootHintCache = {
      theme: isBootThemeId(patch.theme) ? patch.theme : current.theme,
      appearanceMode: isAppearanceMode(patch.appearanceMode)
        ? patch.appearanceMode
        : current.appearanceMode,
      locale: isStudioLocale(patch.locale) ? patch.locale : current.locale,
      glassMode: isBootGlassMode(patch.glassMode) ? patch.glassMode : current.glassMode,
      glassIntensity: isBootGlassIntensity(patch.glassIntensity)
        ? patch.glassIntensity
        : current.glassIntensity,
    };
    const encoded = JSON.stringify(next);
    if (encoded.length <= MAX_BOOT_HINT_BYTES) {
      window.localStorage.setItem(BOOT_HINT_STORAGE_KEY, encoded);
    }
  } catch {
    // 受限环境忽略首帧提示写入异常，宿主持久化仍为权威真相源。
  }
}

export function clearBootHint(): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.removeItem(BOOT_HINT_STORAGE_KEY);
  } catch {
    // 忽略受限环境清理异常。
  }
}
