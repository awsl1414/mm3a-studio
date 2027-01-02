import { createDefaultNotificationPreferences, DEFAULT_THEME_ID } from '../../constants';
import { DEFAULT_LOCALE, isStudioLocale, type StudioLocale } from '../../i18n';
import { normalizeCommandError, type StudioTransport } from '../../transport';
import {
  type AmbientEffectIntensity,
  type AmbientVisualEffect,
  type AppearanceMode,
  type AppUpdatePreferencesDto,
  type CustomThemeDefinition,
  type GlassIntensity,
  type GlassSurfaceMode,
  isAmbientEffectIntensity,
  isAmbientVisualEffect,
  isAppearanceMode,
  isAppUpdatePreferencesDto,
  isNotificationPreferencesDto,
  type NotificationPreferencesDto,
  type StudioThemeId,
  type ThemeBaseScheme,
  type VisualPreferencesDto,
} from '../../types';
import type { LogsStore } from '../logs.svelte';
import {
  cloneCustomThemeVariants,
  cloneNotificationPrefs,
  customThemesEqual,
  detectSystemColorScheme,
  isValidThemeId,
  normalizeStoredCustomTheme,
  notificationsEqual,
  serializePreferencesSignature,
} from './helpers';

export interface ThemePreferencesState {
  theme: StudioThemeId;
  activeThemeId: string;
  appearanceMode: AppearanceMode;
  systemScheme: ThemeBaseScheme;
  customThemes: CustomThemeDefinition[];
  locale: StudioLocale;
  overdriveUnlocked: boolean;
  pureMonitorMode: boolean;
  minimizeToTray: boolean;
  launchAtLogin: boolean;
  autoReconnectOnWake: boolean;
  popoverPinned: boolean;
  popoverAutoHideOnBlur: boolean;
  notifications: NotificationPreferencesDto;
  ambientEffect: AmbientVisualEffect;
  ambientEffectIntensity: AmbientEffectIntensity;
  festiveEasterEggsEnabled: boolean;
  glassMode: GlassSurfaceMode;
  glassIntensity: GlassIntensity;
  appUpdate: AppUpdatePreferencesDto;
  preferencesRevision: number;
}

export function buildPreferencesDto(state: ThemePreferencesState): VisualPreferencesDto {
  const isCustomActive = state.customThemes.some((item) => item.id === state.activeThemeId);
  return {
    theme: state.theme,
    appearanceMode: state.appearanceMode,
    locale: state.locale,
    activeThemeId: isCustomActive ? state.activeThemeId : state.theme,
    customThemes: state.customThemes.map((item) => ({
      ...item,
      variants: cloneCustomThemeVariants(item.variants),
    })),
    overdriveUnlocked: state.overdriveUnlocked,
    pureMonitorMode: state.pureMonitorMode,
    minimizeToTray: state.minimizeToTray,
    launchAtLogin: state.launchAtLogin,
    autoReconnectOnWake: state.autoReconnectOnWake,
    popoverPinned: state.popoverPinned,
    popoverAutoHideOnBlur: state.popoverAutoHideOnBlur,
    notifications: cloneNotificationPrefs(state.notifications),
    ambientEffect: state.ambientEffect,
    ambientEffectIntensity: state.ambientEffectIntensity,
    festiveEasterEggsEnabled: state.festiveEasterEggsEnabled,
    glassMode: state.glassMode,
    glassIntensity: state.glassIntensity,
    appUpdate: { ...state.appUpdate },
    preferencesRevision: state.preferencesRevision,
  };
}

export function applyNormalizedPreferences(
  target: ThemePreferencesState,
  prefs: VisualPreferencesDto,
  hostSystemSchemeAuthoritative: boolean,
): {
  localeChanged: boolean;
  glassChanged: boolean;
  shouldSyncHostSystemScheme: boolean;
} {
  const prevAppearanceMode = target.appearanceMode;
  target.overdriveUnlocked = prefs.overdriveUnlocked || target.overdriveUnlocked;
  if (Array.isArray(prefs.customThemes)) {
    const next = prefs.customThemes
      .map(normalizeStoredCustomTheme)
      .filter((x): x is CustomThemeDefinition => x !== null);
    if (!customThemesEqual(target.customThemes, next)) target.customThemes = next;
  }
  if (isAppearanceMode(prefs.appearanceMode)) target.appearanceMode = prefs.appearanceMode;
  const baseBuiltin =
    prefs.theme === 'vdsf-overdrive' && !target.overdriveUnlocked ? DEFAULT_THEME_ID : prefs.theme;
  target.theme = baseBuiltin;
  const reqId = prefs.activeThemeId;
  if (reqId && target.customThemes.some((item) => item.id === reqId)) {
    target.activeThemeId = reqId;
  } else if (
    reqId &&
    isValidThemeId(reqId) &&
    (reqId !== 'vdsf-overdrive' || target.overdriveUnlocked)
  ) {
    target.activeThemeId = reqId;
    target.theme = reqId;
  } else {
    target.activeThemeId = baseBuiltin;
  }

  let shouldSyncHostSystemScheme = false;
  if (target.appearanceMode === 'system') {
    if (!hostSystemSchemeAuthoritative) target.systemScheme = detectSystemColorScheme();
    if (prevAppearanceMode !== 'system') shouldSyncHostSystemScheme = true;
  }

  const nextLocale = isStudioLocale(prefs.locale) ? prefs.locale : DEFAULT_LOCALE;
  const localeChanged = target.locale !== nextLocale;
  target.locale = nextLocale;
  target.pureMonitorMode = prefs.pureMonitorMode;
  target.minimizeToTray = prefs.minimizeToTray;
  target.launchAtLogin = prefs.launchAtLogin;
  target.autoReconnectOnWake = prefs.autoReconnectOnWake;
  target.popoverPinned = prefs.popoverPinned ?? false;
  target.popoverAutoHideOnBlur = prefs.popoverAutoHideOnBlur ?? false;
  const nextNotif = isNotificationPreferencesDto(prefs.notifications)
    ? cloneNotificationPrefs(prefs.notifications)
    : createDefaultNotificationPreferences();
  if (!notificationsEqual(target.notifications, nextNotif)) target.notifications = nextNotif;
  target.ambientEffect = isAmbientVisualEffect(prefs.ambientEffect) ? prefs.ambientEffect : 'off';
  target.ambientEffectIntensity = isAmbientEffectIntensity(prefs.ambientEffectIntensity)
    ? prefs.ambientEffectIntensity
    : 'balanced';
  target.festiveEasterEggsEnabled =
    typeof prefs.festiveEasterEggsEnabled === 'boolean' ? prefs.festiveEasterEggsEnabled : true;
  const nextGlassMode: GlassSurfaceMode =
    prefs.glassMode === 'off' || prefs.glassMode === 'frosted' || prefs.glassMode === 'liquid'
      ? prefs.glassMode
      : 'liquid';
  const nextGlassIntensity: GlassIntensity =
    prefs.glassIntensity === 'subtle' ||
    prefs.glassIntensity === 'balanced' ||
    prefs.glassIntensity === 'vivid'
      ? prefs.glassIntensity
      : 'balanced';
  const glassChanged =
    target.glassMode !== nextGlassMode || target.glassIntensity !== nextGlassIntensity;
  target.glassMode = nextGlassMode;
  target.glassIntensity = nextGlassIntensity;
  if (isAppUpdatePreferencesDto(prefs.appUpdate)) {
    target.appUpdate = {
      autoCheckOnStartup: prefs.appUpdate.autoCheckOnStartup,
      includePrereleases: prefs.appUpdate.includePrereleases,
      skippedVersion: prefs.appUpdate.skippedVersion ?? null,
    };
  }
  return { localeChanged, glassChanged, shouldSyncHostSystemScheme };
}

export async function subscribeThemeTransport(params: {
  transport: StudioTransport;
  logs: LogsStore;
  isCurrent: () => boolean;
  onPreferences: (prefs: VisualPreferencesDto, sig: string) => void;
  onSystemTheme: (scheme: ThemeBaseScheme) => void;
  onStorageReload: (scope: 'all' | 'community' | 'theme' | 'avatar') => void;
}): Promise<Array<() => void>> {
  const { transport, logs, isCurrent } = params;
  const logWarn = (tag: string) => (err: unknown) => {
    logs.push('WARN', 'THEME', `${tag} failed: ${normalizeCommandError(err).message}`);
    return null;
  };
  const unsubs = await Promise.all([
    transport
      .subscribePreferences((prefs) => {
        if (isCurrent()) params.onPreferences(prefs, serializePreferencesSignature(prefs));
      })
      .catch(logWarn('subscribePreferences')),
    transport.subscribeSystemThemeChanged
      ? transport
          .subscribeSystemThemeChanged((scheme) => {
            if (isCurrent()) params.onSystemTheme(scheme);
          })
          .catch(logWarn('subscribeSystemThemeChanged'))
      : Promise.resolve(null),
    transport.subscribeStorageChanged
      ? transport
          .subscribeStorageChanged((event) => {
            if (!isCurrent()) return;
            if (event.domain === 'all') params.onStorageReload('all');
            else if (event.domain === 'kv_state' && event.namespace === 'community')
              params.onStorageReload('community');
            else if (event.domain === 'kv_state' && event.namespace === 'theme')
              params.onStorageReload('theme');
            else if (event.domain === 'asset_blobs' && event.purpose === 'assistant_avatar')
              params.onStorageReload('avatar');
          })
          .catch(logWarn('subscribeStorageChanged'))
      : Promise.resolve(null),
  ]);
  return unsubs.filter((fn): fn is () => void => fn !== null);
}
