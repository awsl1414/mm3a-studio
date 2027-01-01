import { readBootHint } from '../../boot-hint';
import { DEFAULT_APPEARANCE_MODE, DEFAULT_THEME_ID } from '../../constants';
import { type I18nStore, isStudioLocale, type StudioLocale } from '../../i18n';
import { isValidAvatarDataUrl } from '../../mascot-avatar';
import { normalizeCommandError, type StudioTransport } from '../../transport';
import type {
  ActionNotice,
  AppearanceMode,
  CommandError,
  CommunityRegion,
  CustomThemeDefinition,
  GlassIntensity,
  GlassSurfaceMode,
  SecretKeywordId,
  StudioThemeId,
  ThemeBaseScheme,
} from '../../types';
import type { LatestRequestGate } from '../../utils/latest-request-gate';
import type { LogsStore } from '../logs.svelte';
import {
  customThemesEqual,
  detectSystemColorScheme,
  isCommunityRegion,
  isValidThemeId,
  KV_KEY_COMMUNITY_DEFAULT_REGION,
  KV_KEY_CUSTOM_THEMES,
  normalizeStoredCustomTheme,
} from './helpers';

export interface ThemeStoreOptions {
  logs: LogsStore;
  i18n?: I18nStore;
  useHostSystemColorScheme?: () => boolean;
  onNotice?: (notice: ActionNotice) => void;
  onError?: (err: CommandError) => void;
  onSecretQuote?: (index: number) => void;
  onThemeApplied?: (immediate?: boolean, source?: 'local' | 'remote') => void;
  onGlassPreferencesSynced?: (mode: GlassSurfaceMode, intensity: GlassIntensity) => void;
  onKonamiUnlocked?: () => void;
  onSecretKeyword?: (keyword: SecretKeywordId) => void;
}

export function resolveBootHintState(): {
  appearanceMode: AppearanceMode;
  systemScheme: ThemeBaseScheme;
  theme: StudioThemeId;
  overdriveUnlocked: boolean;
  locale: StudioLocale | null;
  glassMode: GlassSurfaceMode | null;
  glassIntensity: GlassIntensity | null;
} {
  const hint = readBootHint();
  const validTheme = hint && isValidThemeId(hint.theme) ? hint.theme : DEFAULT_THEME_ID;
  return {
    appearanceMode: hint?.appearanceMode ?? DEFAULT_APPEARANCE_MODE,
    systemScheme: detectSystemColorScheme(),
    theme: validTheme,
    overdriveUnlocked: validTheme === 'vdsf-overdrive',
    locale: hint && isStudioLocale(hint.locale) ? hint.locale : null,
    glassMode: hint ? hint.glassMode : null,
    glassIntensity: hint ? hint.glassIntensity : null,
  };
}

export async function reloadThemeStorage(params: {
  transport: StudioTransport | null;
  scope: 'all' | 'community' | 'theme' | 'avatar';
  logs: LogsStore;
  communityRegionGate: LatestRequestGate;
  customThemesGate: LatestRequestGate;
  avatarGate: LatestRequestGate;
  getCustomThemes: () => readonly CustomThemeDefinition[];
  setCommunityRegion: (region: CommunityRegion) => void;
  setCustomThemes: (themes: CustomThemeDefinition[]) => void;
  setAssistantAvatar: (dataUrl: string | null) => void;
}): Promise<void> {
  const { transport, scope, logs } = params;
  if (!transport) return;
  const tasks: Promise<void>[] = [];
  if ((scope === 'all' || scope === 'community') && transport.storageGetKvNamespace) {
    const ticket = params.communityRegionGate.next();
    tasks.push(
      transport
        .storageGetKvNamespace('community')
        .then((entries) => {
          if (!params.communityRegionGate.isLatest(ticket)) return;
          const found = entries.find((e) => e.key === KV_KEY_COMMUNITY_DEFAULT_REGION);
          if (found && typeof found.value === 'string' && isCommunityRegion(found.value)) {
            params.setCommunityRegion(found.value);
          }
        })
        .catch((err) => {
          logs.push(
            'WARN',
            'THEME',
            `reload community region failed: ${normalizeCommandError(err).message}`,
          );
        })
        .finally(() => params.communityRegionGate.settle(ticket)),
    );
  }
  if ((scope === 'all' || scope === 'theme') && transport.storageGetKvNamespace) {
    const ticket = params.customThemesGate.next();
    tasks.push(
      transport
        .storageGetKvNamespace('theme')
        .then((entries) => {
          if (!params.customThemesGate.isLatest(ticket)) return;
          const found = entries.find((e) => e.key === KV_KEY_CUSTOM_THEMES);
          if (found && Array.isArray(found.value)) {
            const next = found.value
              .map(normalizeStoredCustomTheme)
              .filter((x): x is CustomThemeDefinition => x !== null);
            if (!customThemesEqual(params.getCustomThemes(), next)) {
              params.setCustomThemes(next);
            }
          }
        })
        .catch((err) => {
          logs.push(
            'WARN',
            'THEME',
            `reload custom themes failed: ${normalizeCommandError(err).message}`,
          );
        })
        .finally(() => params.customThemesGate.settle(ticket)),
    );
  }
  if ((scope === 'all' || scope === 'avatar') && transport.storageGetAssetBlobDataUrl) {
    const ticket = params.avatarGate.next();
    tasks.push(
      transport
        .storageGetAssetBlobDataUrl('assistant_avatar')
        .then((dataUrl) => {
          if (!params.avatarGate.isLatest(ticket)) return;
          params.setAssistantAvatar(dataUrl && isValidAvatarDataUrl(dataUrl) ? dataUrl : null);
        })
        .catch((err) => {
          logs.push(
            'WARN',
            'THEME',
            `reload assistant avatar failed: ${normalizeCommandError(err).message}`,
          );
        })
        .finally(() => params.avatarGate.settle(ticket)),
    );
  }
  if (tasks.length > 0) await Promise.all(tasks);
}
