import { readBootHint, writeBootHint } from '../boot-hint';
import {
  BUILTIN_THEME_PALETTES,
  COMMUNITY_REGIONS,
  createDefaultAppUpdatePreferences,
  createDefaultNotificationPreferences,
  DEFAULT_APPEARANCE_MODE,
  DEFAULT_THEME_ID,
  deriveComplementaryPalette,
} from '../constants';
import {
  advanceKonamiProgress,
  advanceSecretKeywordBuffer,
  BADGE_TAP_TRIGGER_COUNT,
  BADGE_TAP_WINDOW_MS,
  deriveAssistantMood,
  isEditableEventTarget,
  KONAMI_SEQUENCE,
  resolveTemporalGreetingId,
  SECRET_ACOUSTIC_QUOTE_COUNT,
  STUDIO_THEMES,
} from '../easter-eggs';
import {
  DEFAULT_LOCALE,
  i18nStore as defaultI18nStore,
  type I18nStore,
  isStudioLocale,
  type Messages,
  type StudioLocale,
  type StudioWindowKind,
} from '../i18n';
import { isValidAvatarDataUrl } from '../mascot-avatar';
import { normalizeCommandError, type StudioTransport } from '../transport';
import {
  type ActionNotice,
  type AmbientEffectIntensity,
  type AmbientVisualEffect,
  type AppearanceMode,
  type AppUpdatePreferencesDto,
  type AssistantMood,
  type AvatarErrorCode,
  type CommandError,
  type CommunityRegion,
  type CustomThemeDefinition,
  type CustomThemeTokens,
  type CustomThemeVariants,
  type GlassIntensity,
  type GlassSurfaceMode,
  isAmbientEffectIntensity,
  isAmbientVisualEffect,
  isAppearanceMode,
  isAppUpdatePreferencesDto,
  isCustomThemeDefinition,
  isCustomThemeTokens,
  isNotificationPreferencesDto,
  isValidHexColor,
  type NavSection,
  type NotificationCategoryPreferencesDto,
  type NotificationDispatchResultDto,
  type NotificationPreferencesDto,
  type SecretKeywordId,
  type StudioSnapshotDto,
  type StudioThemeId,
  type TemporalGreetingId,
  type ThemeBaseScheme,
  type VisualPreferencesDto,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';
import type { LogsStore } from './logs.svelte';

const KV_KEY_COMMUNITY_DEFAULT_REGION = 'community.default_region';
const KV_KEY_CUSTOM_THEMES = 'theme.custom_themes';
const ASSISTANT_AVATAR_BLOB_ID = 'assistant-avatar';

const TOKEN_TO_CSS_VAR: ReadonlyArray<readonly [keyof CustomThemeTokens, string]> = [
  ['bg', '--color-studio-bg'],
  ['surface', '--color-studio-surface'],
  ['panel', '--color-studio-panel'],
  ['elevated', '--color-studio-elevated'],
  ['border', '--color-studio-border'],
  ['ink', '--color-studio-ink'],
  ['muted', '--color-studio-muted'],
  ['accentCyan', '--color-accent-cyan'],
  ['accentRose', '--color-accent-rose'],
  ['accentAmber', '--color-accent-amber'],
];

const DERIVED_CSS_VARS = [
  '--color-studio-border-soft',
  '--color-studio-subtle',
  '--color-studio-disabled',
  '--color-studio-on-accent',
] as const;

const SYSTEM_DARK_MEDIA_QUERY = '(prefers-color-scheme: dark)';
const SYSTEM_LIGHT_MEDIA_QUERY = '(prefers-color-scheme: light)';

function detectSystemColorScheme(): ThemeBaseScheme {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return 'light';
  }
  const darkMatch = window.matchMedia(SYSTEM_DARK_MEDIA_QUERY);
  const lightMatch = window.matchMedia(SYSTEM_LIGHT_MEDIA_QUERY);
  if (darkMatch.matches && !lightMatch.matches) {
    return 'dark';
  }
  return 'light';
}

const ALL_MANAGED_CSS_VARS = [
  ...TOKEN_TO_CSS_VAR.map(([, cssVar]) => cssVar),
  ...DERIVED_CSS_VARS,
] as const;

export type CustomThemeValidationErrorCode =
  'invalid_json' | 'invalid_name' | 'invalid_base_scheme' | 'invalid_token';

export type CustomThemeMutationResult =
  | { ok: true; theme: CustomThemeDefinition }
  | { ok: false; errorCode: CustomThemeValidationErrorCode; invalidField?: string };

function isValidThemeId(raw: string | null): raw is StudioThemeId {
  return raw === 'starlight-monitor' || raw === 'sakura-sky' || raw === 'vdsf-overdrive';
}

function isCommunityRegion(raw: string | null): raw is CommunityRegion {
  return raw !== null && (COMMUNITY_REGIONS as readonly string[]).includes(raw);
}

function normalizeTokensLower(tokens: CustomThemeTokens): CustomThemeTokens {
  return {
    bg: tokens.bg.toLowerCase(),
    surface: tokens.surface.toLowerCase(),
    panel: tokens.panel.toLowerCase(),
    elevated: tokens.elevated.toLowerCase(),
    border: tokens.border.toLowerCase(),
    ink: tokens.ink.toLowerCase(),
    muted: tokens.muted.toLowerCase(),
    accentCyan: tokens.accentCyan.toLowerCase(),
    accentRose: tokens.accentRose.toLowerCase(),
    accentAmber: tokens.accentAmber.toLowerCase(),
  };
}

function cloneCustomThemeVariants(variants: CustomThemeVariants): CustomThemeVariants {
  return {
    light: { ...variants.light },
    dark: { ...variants.dark },
  };
}

function normalizeStoredCustomTheme(raw: unknown): CustomThemeDefinition | null {
  if (isCustomThemeDefinition(raw)) {
    return {
      id: raw.id,
      name: raw.name,
      variants: {
        light: normalizeTokensLower(raw.variants.light),
        dark: normalizeTokensLower(raw.variants.dark),
      },
    };
  }
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return null;
  const obj = raw as Record<string, unknown>;
  if (
    typeof obj.id !== 'string' ||
    !/^[a-z0-9][a-z0-9_-]{0,63}$/.test(obj.id) ||
    isValidThemeId(obj.id)
  ) {
    return null;
  }
  const cleanName = typeof obj.name === 'string' ? obj.name.trim() : '';
  if (cleanName.length < 1 || cleanName.length > 32) return null;
  if (
    (obj.baseScheme === 'light' || obj.baseScheme === 'dark') &&
    isCustomThemeTokens(obj.tokens)
  ) {
    const clean = normalizeTokensLower(obj.tokens);
    const variants: CustomThemeVariants =
      obj.baseScheme === 'light'
        ? { light: clean, dark: deriveComplementaryPalette(clean, 'dark') }
        : { light: deriveComplementaryPalette(clean, 'light'), dark: clean };
    return { id: obj.id, name: cleanName, variants };
  }
  return null;
}

function slugifyThemeId(name: string, existingIds: ReadonlySet<string>): string {
  const ascii = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 28);
  const base = `custom-${ascii || 'palette'}`;
  if (!existingIds.has(base)) {
    return base;
  }
  let idx = 2;
  while (existingIds.has(`${base}-${idx}`)) {
    idx += 1;
  }
  return `${base}-${idx}`;
}

function validateTokenObject(
  tokens: unknown,
  prefix: string,
):
  | { ok: true; cleanTokens: CustomThemeTokens }
  | { ok: false; errorCode: CustomThemeValidationErrorCode; invalidField?: string } {
  if (typeof tokens !== 'object' || tokens === null || Array.isArray(tokens)) {
    return { ok: false, errorCode: 'invalid_token', invalidField: prefix };
  }
  const record = tokens as Record<string, unknown>;
  for (const [key] of TOKEN_TO_CSS_VAR) {
    if (!isValidHexColor(record[key])) {
      return { ok: false, errorCode: 'invalid_token', invalidField: key };
    }
  }
  if (!isCustomThemeTokens(tokens)) {
    return { ok: false, errorCode: 'invalid_token', invalidField: prefix };
  }
  return {
    ok: true,
    cleanTokens: normalizeTokensLower(tokens),
  };
}

function validateDualThemeFields(
  name: string,
  variants: unknown,
):
  | { ok: true; cleanName: string; cleanVariants: CustomThemeVariants }
  | { ok: false; errorCode: CustomThemeValidationErrorCode; invalidField?: string } {
  const cleanName = typeof name === 'string' ? name.trim() : '';
  if (cleanName.length < 1 || cleanName.length > 32) {
    return { ok: false, errorCode: 'invalid_name' };
  }
  if (typeof variants !== 'object' || variants === null || Array.isArray(variants)) {
    return { ok: false, errorCode: 'invalid_token', invalidField: 'variants' };
  }
  const rec = variants as Record<string, unknown>;
  const lightCheck = validateTokenObject(rec.light, 'light');
  if (!lightCheck.ok) return lightCheck;
  const darkCheck = validateTokenObject(rec.dark, 'dark');
  if (!darkCheck.ok) return darkCheck;
  return {
    ok: true,
    cleanName,
    cleanVariants: {
      light: lightCheck.cleanTokens,
      dark: darkCheck.cleanTokens,
    },
  };
}

function formatLocalDateKey(now: Date): string {
  const year = now.getFullYear();
  const month = String(now.getMonth() + 1).padStart(2, '0');
  const day = String(now.getDate()).padStart(2, '0');
  return `${year}-${month}-${day}`;
}

function cloneNotificationPrefs(prefs: NotificationPreferencesDto): NotificationPreferencesDto {
  return {
    enabled: prefs.enabled,
    categories: {
      deviceEvents: prefs.categories.deviceEvents,
      otaEvents: prefs.categories.otaEvents,
      automationAndPower: prefs.categories.automationAndPower,
      careGreetings: prefs.categories.careGreetings,
      trayHints: prefs.categories.trayHints,
    },
    trayMinimizeHintShown: prefs.trayMinimizeHintShown,
    lastGreetingNoticeKey: prefs.lastGreetingNoticeKey ?? null,
  };
}

function notificationsEqual(a: NotificationPreferencesDto, b: NotificationPreferencesDto): boolean {
  return (
    a.enabled === b.enabled &&
    a.trayMinimizeHintShown === b.trayMinimizeHintShown &&
    (a.lastGreetingNoticeKey ?? null) === (b.lastGreetingNoticeKey ?? null) &&
    a.categories.deviceEvents === b.categories.deviceEvents &&
    a.categories.otaEvents === b.categories.otaEvents &&
    a.categories.automationAndPower === b.categories.automationAndPower &&
    a.categories.careGreetings === b.categories.careGreetings &&
    a.categories.trayHints === b.categories.trayHints
  );
}

function customThemeTokensEqual(a: CustomThemeTokens, b: CustomThemeTokens): boolean {
  const keysA = Object.keys(a) as Array<keyof CustomThemeTokens>;
  const keysB = Object.keys(b) as Array<keyof CustomThemeTokens>;
  if (keysA.length !== keysB.length) return false;
  for (const key of keysA) {
    if (a[key] !== b[key]) return false;
  }
  return true;
}

function customThemesEqual(
  a: readonly CustomThemeDefinition[],
  b: readonly CustomThemeDefinition[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    const ta = a[i];
    const tb = b[i];
    if (
      ta.id !== tb.id ||
      ta.name !== tb.name ||
      !customThemeTokensEqual(ta.variants.light, tb.variants.light) ||
      !customThemeTokensEqual(ta.variants.dark, tb.variants.dark)
    ) {
      return false;
    }
  }
  return true;
}

function serializePreferencesSignature(prefs: VisualPreferencesDto): string {
  const n = prefs.notifications;
  const u = prefs.appUpdate;
  const customSig = (prefs.customThemes ?? [])
    .map(
      (t) =>
        `${t.id}:${t.name}:${Object.values(t.variants.light).join(',')}:${Object.values(t.variants.dark).join(',')}`,
    )
    .join(';');
  return [
    prefs.theme,
    prefs.appearanceMode ?? '',
    prefs.locale,
    prefs.activeThemeId ?? '',
    prefs.overdriveUnlocked ? '1' : '0',
    prefs.pureMonitorMode ? '1' : '0',
    prefs.minimizeToTray ? '1' : '0',
    prefs.launchAtLogin ? '1' : '0',
    prefs.autoReconnectOnWake ? '1' : '0',
    prefs.popoverPinned ? '1' : '0',
    prefs.popoverAutoHideOnBlur ? '1' : '0',
    prefs.ambientEffect ?? '',
    prefs.ambientEffectIntensity ?? '',
    prefs.festiveEasterEggsEnabled ? '1' : '0',
    prefs.glassMode ?? '',
    prefs.glassIntensity ?? '',
    n
      ? `${n.enabled ? 1 : 0}${n.trayMinimizeHintShown ? 1 : 0}:${n.lastGreetingNoticeKey ?? ''}:${n.categories.deviceEvents ? 1 : 0}${n.categories.otaEvents ? 1 : 0}${n.categories.automationAndPower ? 1 : 0}${n.categories.careGreetings ? 1 : 0}${n.categories.trayHints ? 1 : 0}`
      : '',
    u
      ? `${u.autoCheckOnStartup ? 1 : 0}${u.includePrereleases ? 1 : 0}:${u.skippedVersion ?? ''}`
      : '',
    customSig,
  ].join('|');
}

export class ThemeStore {
  theme = $state<StudioThemeId>(DEFAULT_THEME_ID);
  activeThemeId = $state<string>(DEFAULT_THEME_ID);
  appearanceMode = $state<AppearanceMode>(DEFAULT_APPEARANCE_MODE);
  systemScheme = $state<ThemeBaseScheme>(detectSystemColorScheme());
  customThemes = $state<CustomThemeDefinition[]>([]);
  locale = $state<StudioLocale>(DEFAULT_LOCALE);
  overdriveUnlocked = $state(false);
  pureMonitorMode = $state(false);
  minimizeToTray = $state(true);
  launchAtLogin = $state(false);
  autoReconnectOnWake = $state(true);
  popoverPinned = $state(true);
  popoverAutoHideOnBlur = $state(false);
  notifications = $state<NotificationPreferencesDto>(createDefaultNotificationPreferences());
  ambientEffect = $state<AmbientVisualEffect>('off');
  ambientEffectIntensity = $state<AmbientEffectIntensity>('balanced');
  festiveEasterEggsEnabled = $state<boolean>(true);
  glassMode = $state<GlassSurfaceMode>('liquid');
  glassIntensity = $state<GlassIntensity>('balanced');
  appUpdate = $state<AppUpdatePreferencesDto>(createDefaultAppUpdatePreferences());
  communityDefaultRegion = $state<CommunityRegion>('cn');
  customAssistantAvatar = $state<string | null>(null);
  avatarErrorCode = $state<AvatarErrorCode | null>(null);
  secretQuoteIndex = $state<number | null>(null);
  temporalGreetingId = $state<TemporalGreetingId | null>(resolveTemporalGreetingId());
  lastError = $state<CommandError | null>(null);

  private previewOverride: { scheme: ThemeBaseScheme; tokens: CustomThemeTokens } | null = null;
  private transport: StudioTransport | null = null;
  private unlistenPrefs: (() => void) | null = null;
  private unlistenSystemTheme: (() => void) | null = null;
  private unlistenStorageChanged: (() => void) | null = null;
  private removeSystemSchemeListener: (() => void) | null = null;
  private initGeneration = 0;
  private systemSchemeSyncSeq = 0;
  private hostSystemSchemeAuthoritative = false;
  private prefsWriteSeq = 0;
  private prefsWritesInFlight = 0;
  private lastAppliedPrefsSignature: string | null = null;
  private lastAppliedDomSignature: string | null = null;
  private lastBootHintSignature: string | null = null;
  private hasInlineCustomCssVars = false;
  private lastAuthoritativePrefs: VisualPreferencesDto | null = null;
  private deferredBroadcastPrefs: VisualPreferencesDto | null = null;
  private readonly inFlightPayloadSigs = new Set<string>();
  private readonly communityRegionGate = new LatestRequestGate();
  private readonly customThemesGate = new LatestRequestGate();
  private readonly avatarGate = new LatestRequestGate();
  private konamiIndex = 0;
  private secretKeywordBuffer = '';
  private badgeTapCount = 0;
  private badgeTapWindowStart = 0;
  private quoteCursor = 0;
  private readonly logs: LogsStore;
  private readonly i18n: I18nStore;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly onError?: (err: CommandError) => void;
  private readonly onSecretQuote?: (index: number) => void;
  private readonly onThemeApplied?: (immediate?: boolean) => void;
  private readonly onGlassPreferencesSynced?: (
    mode: GlassSurfaceMode,
    intensity: GlassIntensity,
  ) => void;
  private readonly onKonamiUnlocked?: () => void;
  private readonly onSecretKeyword?: (keyword: SecretKeywordId) => void;
  private readonly useHostSystemColorScheme: () => boolean;

  themeMeta = $derived(STUDIO_THEMES[this.theme]);
  resolvedScheme = $derived<ThemeBaseScheme>(
    this.appearanceMode === 'system' ? this.systemScheme : this.appearanceMode,
  );
  activeCustomTheme = $derived(
    this.customThemes.find((item) => item.id === this.activeThemeId) ?? null,
  );

  constructor(options: {
    logs: LogsStore;
    i18n?: I18nStore;
    useHostSystemColorScheme?: () => boolean;
    onNotice?: (notice: ActionNotice) => void;
    onError?: (err: CommandError) => void;
    onSecretQuote?: (index: number) => void;
    onThemeApplied?: (immediate?: boolean) => void;
    onGlassPreferencesSynced?: (mode: GlassSurfaceMode, intensity: GlassIntensity) => void;
    onKonamiUnlocked?: () => void;
    onSecretKeyword?: (keyword: SecretKeywordId) => void;
  }) {
    this.logs = options.logs;
    this.i18n = options.i18n ?? defaultI18nStore;
    this.useHostSystemColorScheme =
      options.useHostSystemColorScheme ??
      (() => !(typeof __MM3A_MOBILE_BUILD__ !== 'undefined' && __MM3A_MOBILE_BUILD__));
    this.onNotice = options.onNotice;
    this.onError = options.onError;
    this.onSecretQuote = options.onSecretQuote;
    this.onThemeApplied = options.onThemeApplied;
    this.onGlassPreferencesSynced = options.onGlassPreferencesSynced;
    this.onKonamiUnlocked = options.onKonamiUnlocked;
    this.onSecretKeyword = options.onSecretKeyword;
  }

  deriveMood(activeSection: NavSection, snapshot: StudioSnapshotDto): AssistantMood {
    return deriveAssistantMood({
      theme: this.theme,
      activeSection,
      snapshot,
    });
  }

  getActivePalette(): { scheme: ThemeBaseScheme; tokens: CustomThemeTokens } {
    const scheme = this.resolvedScheme;
    if (this.activeCustomTheme) {
      return {
        scheme,
        tokens: { ...this.activeCustomTheme.variants[scheme] },
      };
    }
    return {
      scheme,
      tokens: { ...BUILTIN_THEME_PALETTES[this.theme][scheme] },
    };
  }

  applyDocumentTheme(): void {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;

    const customSource =
      this.previewOverride ??
      (this.activeCustomTheme
        ? {
            scheme: this.resolvedScheme,
            tokens: this.activeCustomTheme.variants[this.resolvedScheme],
          }
        : null);

    if (customSource && isCustomThemeTokens(customSource.tokens)) {
      const scheme = customSource.scheme;
      const customSig = `${this.theme}|${scheme}|custom:${TOKEN_TO_CSS_VAR.map(([k]) => customSource.tokens[k]).join(',')}`;
      if (
        customSig === this.lastAppliedDomSignature &&
        root.dataset.theme === this.theme &&
        root.dataset.scheme === scheme
      ) {
        return;
      }
      const isLight = scheme === 'light';
      if (root.dataset.theme !== this.theme) root.dataset.theme = this.theme;
      if (root.dataset.scheme !== scheme) root.dataset.scheme = scheme;
      if (root.classList.contains('dark') === isLight) {
        root.classList.toggle('dark', !isLight);
      }
      if (root.style.colorScheme !== scheme) root.style.colorScheme = scheme;
      for (const [key, cssVar] of TOKEN_TO_CSS_VAR) {
        const color = customSource.tokens[key];
        if (isValidHexColor(color)) {
          root.style.setProperty(cssVar, color);
        }
      }
      root.style.setProperty('--color-studio-border-soft', customSource.tokens.border);
      root.style.setProperty('--color-studio-subtle', customSource.tokens.muted);
      root.style.setProperty(
        '--color-studio-disabled',
        isLight
          ? `color-mix(in oklab, ${customSource.tokens.muted} 88%, ${customSource.tokens.panel})`
          : `color-mix(in oklab, ${customSource.tokens.muted} 82%, ${customSource.tokens.panel})`,
      );
      root.style.setProperty('--color-studio-on-accent', isLight ? '#ffffff' : '#0b0c10');
      this.hasInlineCustomCssVars = true;
      this.lastAppliedDomSignature = customSig;
      this.onThemeApplied?.();
      return;
    }

    const scheme = this.resolvedScheme;
    const builtinSig = `${this.theme}|${scheme}|builtin`;
    if (
      builtinSig === this.lastAppliedDomSignature &&
      !this.hasInlineCustomCssVars &&
      root.dataset.theme === this.theme &&
      root.dataset.scheme === scheme
    ) {
      return;
    }

    if (this.hasInlineCustomCssVars) {
      for (const cssVar of ALL_MANAGED_CSS_VARS) {
        root.style.removeProperty(cssVar);
      }
      this.hasInlineCustomCssVars = false;
    }
    const isLight = scheme === 'light';
    if (root.dataset.theme !== this.theme) root.dataset.theme = this.theme;
    if (root.dataset.scheme !== scheme) root.dataset.scheme = scheme;
    if (root.classList.contains('dark') === isLight) {
      root.classList.toggle('dark', !isLight);
    }
    if (root.style.colorScheme !== scheme) root.style.colorScheme = scheme;
    this.lastAppliedDomSignature = builtinSig;
    this.onThemeApplied?.();
  }

  /** 在设置页主题工坊中启用实时所见即所得预览（未点击保存时不落盘）。 */
  previewCustomTheme(scheme: ThemeBaseScheme, tokens: CustomThemeTokens): void {
    if (!isCustomThemeTokens(tokens)) return;
    this.previewOverride = { scheme, tokens: { ...tokens } };
    this.applyDocumentTheme();
  }

  clearCustomThemePreview(): void {
    if (!this.previewOverride) return;
    this.previewOverride = null;
    this.applyDocumentTheme();
  }

  hasStoredVisualPreferences(): boolean {
    return readBootHint() !== null;
  }

  private captureAuthoritativeBaselineIfNeeded(): void {
    if (!this.lastAuthoritativePrefs) {
      this.lastAuthoritativePrefs = this.toPreferencesDto();
    }
    this.lastAppliedPrefsSignature = null;
  }

  private writeLocalPreferencesCache(): void {
    const nextSig = `${this.theme}|${this.appearanceMode}|${this.locale}|${this.glassMode}|${this.glassIntensity}`;
    if (nextSig === this.lastBootHintSignature) {
      return;
    }
    this.lastBootHintSignature = nextSig;
    writeBootHint({
      theme: this.theme,
      appearanceMode: this.appearanceMode,
      locale: this.locale,
      glassMode: this.glassMode,
      glassIntensity: this.glassIntensity,
    });
  }

  private persistCustomThemesToStorage(): void {
    if (!this.transport?.storageSetKvEntry) return;
    void this.transport
      .storageSetKvEntry(
        KV_KEY_CUSTOM_THEMES,
        'theme',
        this.customThemes.map((item) => ({
          ...item,
          variants: cloneCustomThemeVariants(item.variants),
        })),
      )
      .catch((err) => {
        const normalized = normalizeCommandError(err);
        this.logs.push(
          'WARN',
          'THEME',
          `storageSetKvEntry(custom_themes) failed: ${normalized.message}`,
        );
      });
  }

  private applySystemSchemeUpdate(
    scheme: ThemeBaseScheme,
    persistHost = false,
    immediateGlass = false,
  ): void {
    this.systemScheme = scheme;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    if (immediateGlass) {
      this.onThemeApplied?.(true);
    }
    if (persistHost) {
      void this.persistPreferencesToHost();
    }
  }

  /**
   * 仅桌面端向 Tauri 宿主查询 OS 外观（macOS 经 NSUserDefaults 规避 NSWindow.appearance 污染）；
   * 移动端 WebView 原生 `matchMedia('(prefers-color-scheme: dark)')` 即为系统真实明暗真值。
   */
  private canUseHostSystemColorScheme(transport: StudioTransport | null = this.transport): boolean {
    return Boolean(transport?.getSystemColorScheme && this.useHostSystemColorScheme());
  }

  /**
   * 主动向 Tauri 宿主查询操作系统真实外观（macOS 经 NSUserDefaults 读取，免疫 NSWindow.appearance 污染），
   * 并在当前处于跟随系统模式时仅更新极性（绝不篡改当前主题家族）。
   */
  async syncSystemColorSchemeFromHost(
    options: { persistHost?: boolean; immediateGlass?: boolean } = {},
  ): Promise<ThemeBaseScheme> {
    const persistHost = options.persistHost ?? false;
    const immediateGlass = options.immediateGlass ?? false;
    const transport = this.transport;
    if (!this.canUseHostSystemColorScheme(transport) || !transport?.getSystemColorScheme) {
      const fallback = detectSystemColorScheme();
      if (this.appearanceMode === 'system') {
        this.applySystemSchemeUpdate(fallback, persistHost, immediateGlass);
      } else {
        this.systemScheme = fallback;
      }
      return fallback;
    }

    const seq = ++this.systemSchemeSyncSeq;
    try {
      const scheme = await transport.getSystemColorScheme();
      if (seq !== this.systemSchemeSyncSeq) {
        return this.systemScheme;
      }
      this.hostSystemSchemeAuthoritative = true;
      this.systemScheme = scheme;
      if (this.appearanceMode === 'system') {
        this.applySystemSchemeUpdate(scheme, persistHost, immediateGlass);
      }
      return scheme;
    } catch (err) {
      if (seq !== this.systemSchemeSyncSeq) {
        return this.systemScheme;
      }
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'THEME', `getSystemColorScheme failed: ${normalized.message}`);
      const fallback = detectSystemColorScheme();
      if (this.appearanceMode === 'system') {
        this.applySystemSchemeUpdate(fallback, persistHost, immediateGlass);
      }
      return fallback;
    }
  }

  attachSystemSchemeListener(): void {
    if (typeof window === 'undefined') return;

    if (!this.removeSystemSchemeListener && typeof window.matchMedia === 'function') {
      const darkMedia = window.matchMedia(SYSTEM_DARK_MEDIA_QUERY);
      const handleMediaChange = () => {
        // 手动锁定浅色/深色时，macOS NSWindow.setAppearance 会污染 WKWebView matchMedia，
        // 仅在 appearanceMode === 'system' 时响应系统外观变化。
        if (this.appearanceMode !== 'system') {
          return;
        }
        if (this.canUseHostSystemColorScheme()) {
          void this.syncSystemColorSchemeFromHost({
            persistHost: false,
            immediateGlass: true,
          });
          return;
        }
        this.applySystemSchemeUpdate(detectSystemColorScheme(), false, true);
      };
      if (typeof darkMedia.addEventListener === 'function') {
        darkMedia.addEventListener('change', handleMediaChange);
        this.removeSystemSchemeListener = () =>
          darkMedia.removeEventListener('change', handleMediaChange);
      }
    }
  }

  /** 正交切换外观极性（浅色 / 深色 / 跟随系统），严格保持当前主题家族不变。 */
  setAppearanceMode(mode: AppearanceMode): void {
    if (!isAppearanceMode(mode)) return;
    this.captureAuthoritativeBaselineIfNeeded();
    this.previewOverride = null;
    this.appearanceMode = mode;
    if (mode === 'system') {
      if (this.canUseHostSystemColorScheme()) {
        this.writeLocalPreferencesCache();
        this.applyDocumentTheme();
        this.onThemeApplied?.(true);
        void this.syncSystemColorSchemeFromHost({ persistHost: true, immediateGlass: true });
        return;
      }
      this.applySystemSchemeUpdate(detectSystemColorScheme(), true, true);
      return;
    }
    this.systemSchemeSyncSeq += 1;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.onThemeApplied?.(true);
    void this.persistPreferencesToHost();
  }

  hydrateFromStorage(windowKind: StudioWindowKind = 'main'): void {
    const hint = readBootHint();
    this.appearanceMode = hint?.appearanceMode ?? DEFAULT_APPEARANCE_MODE;
    this.systemScheme = detectSystemColorScheme();
    if (hint && isValidThemeId(hint.theme)) {
      if (hint.theme === 'vdsf-overdrive') {
        this.overdriveUnlocked = true;
      }
      this.theme = hint.theme;
      this.activeThemeId = hint.theme;
    } else {
      this.theme = DEFAULT_THEME_ID;
      this.activeThemeId = DEFAULT_THEME_ID;
    }

    if (hint && isStudioLocale(hint.locale)) {
      this.locale = hint.locale;
    }
    if (hint) {
      this.glassMode = hint.glassMode;
      this.glassIntensity = hint.glassIntensity;
    }
    this.attachSystemSchemeListener();
    this.applyDocumentTheme();
    this.i18n.applyLocale(this.locale, windowKind);
  }

  applyPreferences(prefs: VisualPreferencesDto): void {
    const incomingSig = serializePreferencesSignature(prefs);
    if (incomingSig === this.lastAppliedPrefsSignature && this.lastAppliedDomSignature !== null) {
      return;
    }

    const prevAppearanceMode = this.appearanceMode;
    this.overdriveUnlocked = prefs.overdriveUnlocked || this.overdriveUnlocked;
    if (Array.isArray(prefs.customThemes)) {
      if (prefs.customThemes.length === 0) {
        if (this.customThemes.length > 0) {
          this.customThemes = [];
        }
      } else {
        const nextCustomThemes = prefs.customThemes
          .map(normalizeStoredCustomTheme)
          .filter((item): item is CustomThemeDefinition => item !== null);
        if (!customThemesEqual(this.customThemes, nextCustomThemes)) {
          this.customThemes = nextCustomThemes;
        }
      }
    }

    if (isAppearanceMode(prefs.appearanceMode)) {
      this.appearanceMode = prefs.appearanceMode;
    }

    const baseBuiltin =
      prefs.theme === 'vdsf-overdrive' && !this.overdriveUnlocked ? DEFAULT_THEME_ID : prefs.theme;
    this.theme = baseBuiltin;

    const requestedActiveId = prefs.activeThemeId;
    if (requestedActiveId && this.customThemes.some((item) => item.id === requestedActiveId)) {
      this.activeThemeId = requestedActiveId;
    } else if (
      requestedActiveId &&
      isValidThemeId(requestedActiveId) &&
      (requestedActiveId !== 'vdsf-overdrive' || this.overdriveUnlocked)
    ) {
      this.activeThemeId = requestedActiveId;
      this.theme = requestedActiveId;
    } else {
      this.activeThemeId = baseBuiltin;
    }

    if (this.appearanceMode === 'system') {
      if (!this.hostSystemSchemeAuthoritative) {
        this.systemScheme = detectSystemColorScheme();
      }
      if (prevAppearanceMode !== 'system' && this.canUseHostSystemColorScheme()) {
        void this.syncSystemColorSchemeFromHost({ persistHost: false, immediateGlass: true });
      }
    }

    const nextLocale = isStudioLocale(prefs.locale) ? prefs.locale : DEFAULT_LOCALE;
    const localeChanged = this.locale !== nextLocale;
    this.locale = nextLocale;
    this.pureMonitorMode = prefs.pureMonitorMode;
    this.minimizeToTray = prefs.minimizeToTray;
    this.launchAtLogin = prefs.launchAtLogin;
    this.autoReconnectOnWake = prefs.autoReconnectOnWake;
    this.popoverPinned = prefs.popoverPinned ?? true;
    this.popoverAutoHideOnBlur = prefs.popoverAutoHideOnBlur ?? false;
    const nextNotifications = isNotificationPreferencesDto(prefs.notifications)
      ? cloneNotificationPrefs(prefs.notifications)
      : createDefaultNotificationPreferences();
    if (!notificationsEqual(this.notifications, nextNotifications)) {
      this.notifications = nextNotifications;
    }
    this.ambientEffect = isAmbientVisualEffect(prefs.ambientEffect) ? prefs.ambientEffect : 'off';
    this.ambientEffectIntensity = isAmbientEffectIntensity(prefs.ambientEffectIntensity)
      ? prefs.ambientEffectIntensity
      : 'balanced';
    this.festiveEasterEggsEnabled =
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
      this.glassMode !== nextGlassMode || this.glassIntensity !== nextGlassIntensity;
    this.glassMode = nextGlassMode;
    this.glassIntensity = nextGlassIntensity;
    if (isAppUpdatePreferencesDto(prefs.appUpdate)) {
      this.appUpdate = {
        autoCheckOnStartup: prefs.appUpdate.autoCheckOnStartup,
        includePrereleases: prefs.appUpdate.includePrereleases,
        skippedVersion: prefs.appUpdate.skippedVersion ?? null,
      };
    }

    this.lastAuthoritativePrefs = this.toPreferencesDto();
    this.lastAppliedPrefsSignature = incomingSig;

    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    if (localeChanged || this.i18n.locale !== this.locale) {
      this.i18n.applyLocale(this.locale);
    }
    if (glassChanged) {
      this.onGlassPreferencesSynced?.(this.glassMode, this.glassIntensity);
    }
  }

  toPreferencesDto(): VisualPreferencesDto {
    const isCustomActive = this.customThemes.some((item) => item.id === this.activeThemeId);
    return {
      theme: this.theme,
      appearanceMode: this.appearanceMode,
      locale: this.locale,
      activeThemeId: isCustomActive ? this.activeThemeId : this.theme,
      customThemes: this.customThemes.map((item) => ({
        ...item,
        variants: cloneCustomThemeVariants(item.variants),
      })),
      overdriveUnlocked: this.overdriveUnlocked,
      pureMonitorMode: this.pureMonitorMode,
      minimizeToTray: this.minimizeToTray,
      launchAtLogin: this.launchAtLogin,
      autoReconnectOnWake: this.autoReconnectOnWake,
      popoverPinned: this.popoverPinned,
      popoverAutoHideOnBlur: this.popoverAutoHideOnBlur,
      notifications: cloneNotificationPrefs(this.notifications),
      ambientEffect: this.ambientEffect,
      ambientEffectIntensity: this.ambientEffectIntensity,
      festiveEasterEggsEnabled: this.festiveEasterEggsEnabled,
      glassMode: this.glassMode,
      glassIntensity: this.glassIntensity,
      appUpdate: {
        autoCheckOnStartup: this.appUpdate.autoCheckOnStartup,
        includePrereleases: this.appUpdate.includePrereleases,
        skippedVersion: this.appUpdate.skippedVersion,
      },
    };
  }

  setGlassPreferences(mode: GlassSurfaceMode, intensity: GlassIntensity): void {
    if (this.glassMode === mode && this.glassIntensity === intensity) return;
    this.captureAuthoritativeBaselineIfNeeded();
    this.glassMode = mode;
    this.glassIntensity = intensity;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  async reloadFromStorage(scope: 'all' | 'community' | 'theme' | 'avatar' = 'all'): Promise<void> {
    const transport = this.transport;
    if (!transport) return;
    const tasks: Promise<void>[] = [];
    if ((scope === 'all' || scope === 'community') && transport.storageGetKvNamespace) {
      const ticket = this.communityRegionGate.next();
      tasks.push(
        transport
          .storageGetKvNamespace('community')
          .then((entries) => {
            if (!this.communityRegionGate.isLatest(ticket)) return;
            const found = entries.find((e) => e.key === KV_KEY_COMMUNITY_DEFAULT_REGION);
            if (found && typeof found.value === 'string' && isCommunityRegion(found.value)) {
              this.communityDefaultRegion = found.value;
            }
          })
          .catch((err) => {
            const normalized = normalizeCommandError(err);
            this.logs.push(
              'WARN',
              'THEME',
              `reload community region failed: ${normalized.message}`,
            );
          })
          .finally(() => {
            this.communityRegionGate.settle(ticket);
          }),
      );
    }
    if ((scope === 'all' || scope === 'theme') && transport.storageGetKvNamespace) {
      const ticket = this.customThemesGate.next();
      tasks.push(
        transport
          .storageGetKvNamespace('theme')
          .then((entries) => {
            if (!this.customThemesGate.isLatest(ticket)) return;
            const found = entries.find((e) => e.key === KV_KEY_CUSTOM_THEMES);
            if (found && Array.isArray(found.value)) {
              const nextCustomThemes = found.value
                .map(normalizeStoredCustomTheme)
                .filter((item): item is CustomThemeDefinition => item !== null);
              if (!customThemesEqual(this.customThemes, nextCustomThemes)) {
                this.customThemes = nextCustomThemes;
                this.applyDocumentTheme();
              }
            }
          })
          .catch((err) => {
            const normalized = normalizeCommandError(err);
            this.logs.push('WARN', 'THEME', `reload custom themes failed: ${normalized.message}`);
          })
          .finally(() => {
            this.customThemesGate.settle(ticket);
          }),
      );
    }
    if ((scope === 'all' || scope === 'avatar') && transport.storageGetAssetBlobDataUrl) {
      const ticket = this.avatarGate.next();
      tasks.push(
        transport
          .storageGetAssetBlobDataUrl('assistant_avatar')
          .then((dataUrl) => {
            if (!this.avatarGate.isLatest(ticket)) return;
            this.customAssistantAvatar = dataUrl && isValidAvatarDataUrl(dataUrl) ? dataUrl : null;
          })
          .catch((err) => {
            const normalized = normalizeCommandError(err);
            this.logs.push(
              'WARN',
              'THEME',
              `reload assistant avatar failed: ${normalized.message}`,
            );
          })
          .finally(() => {
            this.avatarGate.settle(ticket);
          }),
      );
    }
    if (tasks.length > 0) {
      await Promise.all(tasks);
    }
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.initGeneration;
    this.teardown();
    this.transport = transport;

    const [unsubPrefs, unsubSysTheme, unsubStorage] = await Promise.all([
      transport
        .subscribePreferences((prefs) => {
          if (gen !== this.initGeneration) return;
          // 写盘在途期间：忽略自身写回回声，但暂存来自另一窗口的跨窗变更并在写盘落定后对齐。
          if (this.prefsWritesInFlight > 0) {
            const incomingSig = serializePreferencesSignature(prefs);
            if (!this.inFlightPayloadSigs.has(incomingSig)) {
              this.deferredBroadcastPrefs = prefs;
            }
            return;
          }
          this.applyPreferences(prefs);
        })
        .catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logs.push('WARN', 'PREFS', `subscribePreferences failed: ${normalized.message}`);
          return null;
        }),
      transport.subscribeSystemThemeChanged
        ? transport
            .subscribeSystemThemeChanged((scheme) => {
              if (gen !== this.initGeneration) return;
              if (this.appearanceMode !== 'system') return;
              this.hostSystemSchemeAuthoritative = true;
              this.applySystemSchemeUpdate(scheme, false, true);
            })
            .catch((err) => {
              const normalized = normalizeCommandError(err);
              this.logs.push(
                'WARN',
                'THEME',
                `subscribeSystemThemeChanged failed: ${normalized.message}`,
              );
              return null;
            })
        : Promise.resolve(null),
      transport.subscribeStorageChanged
        ? transport
            .subscribeStorageChanged((event) => {
              if (gen !== this.initGeneration) return;
              if (event.domain === 'all') {
                void this.reloadFromStorage('all');
              } else if (event.domain === 'kv_state' && event.namespace === 'community') {
                void this.reloadFromStorage('community');
              } else if (event.domain === 'kv_state' && event.namespace === 'theme') {
                void this.reloadFromStorage('theme');
              } else if (event.domain === 'asset_blobs' && event.purpose === 'assistant_avatar') {
                void this.reloadFromStorage('avatar');
              }
            })
            .catch((err) => {
              const normalized = normalizeCommandError(err);
              this.logs.push(
                'WARN',
                'THEME',
                `subscribeStorageChanged failed: ${normalized.message}`,
              );
              return null;
            })
        : Promise.resolve(null),
    ]);

    if (gen !== this.initGeneration) {
      unsubPrefs?.();
      unsubSysTheme?.();
      unsubStorage?.();
      return;
    }
    this.unlistenPrefs = unsubPrefs;
    this.unlistenSystemTheme = unsubSysTheme;
    this.unlistenStorageChanged = unsubStorage;

    const hydrationTasks: Promise<unknown>[] = [this.reloadFromStorage('all')];
    if (this.canUseHostSystemColorScheme(transport)) {
      hydrationTasks.push(
        this.syncSystemColorSchemeFromHost({ persistHost: false, immediateGlass: false }),
      );
    }
    await Promise.all(hydrationTasks);
  }

  destroy(): void {
    this.initGeneration += 1;
    this.systemSchemeSyncSeq += 1;
    this.communityRegionGate.invalidate();
    this.customThemesGate.invalidate();
    this.avatarGate.invalidate();
    this.hostSystemSchemeAuthoritative = false;
    this.previewOverride = null;
    this.deferredBroadcastPrefs = null;
    this.inFlightPayloadSigs.clear();
    this.secretKeywordBuffer = '';
    if (this.removeSystemSchemeListener) {
      this.removeSystemSchemeListener();
      this.removeSystemSchemeListener = null;
    }
    this.teardown();
  }

  private teardown(): void {
    if (this.unlistenPrefs) {
      this.unlistenPrefs();
      this.unlistenPrefs = null;
    }
    if (this.unlistenSystemTheme) {
      this.unlistenSystemTheme();
      this.unlistenSystemTheme = null;
    }
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
  }

  private flushDeferredBroadcastIfIdle(): void {
    if (this.prefsWritesInFlight > 0) return;
    this.inFlightPayloadSigs.clear();
    const deferred = this.deferredBroadcastPrefs;
    if (deferred) {
      this.deferredBroadcastPrefs = null;
      this.lastAppliedPrefsSignature = null;
      this.applyPreferences(deferred);
    }
  }

  private rollbackAfterHostWriteFailure(
    fallbackPrefs: VisualPreferencesDto | null,
    err: CommandError,
  ): void {
    this.lastError = err;
    this.onError?.(err);
    const target = this.deferredBroadcastPrefs ?? this.lastAuthoritativePrefs ?? fallbackPrefs;
    this.deferredBroadcastPrefs = null;
    if (target) {
      this.lastAppliedPrefsSignature = null;
      this.applyPreferences(target);
    }
  }

  async persistPreferencesToHost(): Promise<void> {
    if (!this.transport) return;
    const seq = ++this.prefsWriteSeq;
    const payload = this.toPreferencesDto();
    const payloadSig = serializePreferencesSignature(payload);
    const rollbackFallback = this.lastAuthoritativePrefs;
    this.inFlightPayloadSigs.add(payloadSig);
    this.prefsWritesInFlight += 1;
    try {
      const synced = await this.transport.setVisualPreferences(payload);
      if (seq === this.prefsWriteSeq) {
        this.lastError = null;
        this.lastAppliedPrefsSignature = null;
        this.applyPreferences(synced);
      }
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'PREFS', `setVisualPreferences failed: ${normalized.message}`);
      if (seq === this.prefsWriteSeq) {
        this.rollbackAfterHostWriteFailure(rollbackFallback, normalized);
      }
    } finally {
      this.prefsWritesInFlight = Math.max(0, this.prefsWritesInFlight - 1);
      this.flushDeferredBroadcastIfIdle();
    }
  }

  /** 统一主题家族选择入口：支持任意内置或自定义主题 ID，严格保持 `appearanceMode` 正交不变。 */
  selectTheme(id: string): boolean {
    this.captureAuthoritativeBaselineIfNeeded();
    this.previewOverride = null;
    if (isValidThemeId(id)) {
      this.theme = id;
      this.activeThemeId = id;
      if (id === 'vdsf-overdrive') {
        this.overdriveUnlocked = true;
      }
      this.writeLocalPreferencesCache();
      this.applyDocumentTheme();
      void this.persistPreferencesToHost();
      return true;
    }
    const found = this.customThemes.find((item) => item.id === id);
    if (!found) return false;
    this.activeThemeId = found.id;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    void this.persistPreferencesToHost();
    return true;
  }

  setTheme(next: StudioThemeId): void {
    this.selectTheme(next);
  }

  cycleTheme(): void {
    const order: StudioThemeId[] = this.overdriveUnlocked
      ? ['sakura-sky', 'starlight-monitor', 'vdsf-overdrive']
      : ['sakura-sky', 'starlight-monitor'];
    const currentIndex = order.indexOf(this.theme);
    const next = order[(currentIndex + 1) % order.length];
    this.selectTheme(next);
  }

  createCustomTheme(input: {
    name: string;
    variants: CustomThemeVariants;
  }): CustomThemeMutationResult {
    const checked = validateDualThemeFields(input.name, input.variants);
    if (!checked.ok) return checked;

    const existingIds = new Set(this.customThemes.map((item) => item.id));
    const created: CustomThemeDefinition = {
      id: slugifyThemeId(checked.cleanName, existingIds),
      name: checked.cleanName,
      variants: checked.cleanVariants,
    };
    this.previewOverride = null;
    this.customThemes = [...this.customThemes, created];
    this.activeThemeId = created.id;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.onNotice?.({ kind: 'custom_theme_saved', name: created.name });
    this.persistCustomThemesToStorage();
    void this.persistPreferencesToHost();
    return { ok: true, theme: created };
  }

  updateCustomTheme(def: CustomThemeDefinition): CustomThemeMutationResult {
    const idx = this.customThemes.findIndex((item) => item.id === def.id);
    if (idx < 0) {
      return this.createCustomTheme({
        name: def.name,
        variants: def.variants,
      });
    }
    const checked = validateDualThemeFields(def.name, def.variants);
    if (!checked.ok) return checked;

    const updated: CustomThemeDefinition = {
      id: def.id,
      name: checked.cleanName,
      variants: checked.cleanVariants,
    };
    this.previewOverride = null;
    this.customThemes = this.customThemes.map((item, i) => (i === idx ? updated : item));
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.onNotice?.({ kind: 'custom_theme_saved', name: updated.name });
    this.persistCustomThemesToStorage();
    void this.persistPreferencesToHost();
    return { ok: true, theme: updated };
  }

  deleteCustomTheme(id: string): boolean {
    const target = this.customThemes.find((item) => item.id === id);
    if (!target) return false;
    this.previewOverride = null;
    this.customThemes = this.customThemes.filter((item) => item.id !== id);
    if (this.activeThemeId === id) {
      this.activeThemeId = this.theme;
    }
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.onNotice?.({ kind: 'custom_theme_deleted', name: target.name });
    this.persistCustomThemesToStorage();
    void this.persistPreferencesToHost();
    return true;
  }

  exportCustomThemeJson(id: string): string | null {
    const target = this.customThemes.find((item) => item.id === id);
    if (!target) return null;
    const payload = {
      schemaVersion: '2.0.0',
      id: target.id,
      name: target.name,
      variants: cloneCustomThemeVariants(target.variants),
    };
    this.onNotice?.({ kind: 'custom_theme_exported', name: target.name });
    return JSON.stringify(payload, null, 2);
  }

  importCustomThemeJson(rawJson: string): CustomThemeMutationResult {
    let parsed: unknown;
    try {
      parsed = JSON.parse(rawJson);
    } catch {
      return { ok: false, errorCode: 'invalid_json' };
    }
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
      return { ok: false, errorCode: 'invalid_json' };
    }
    const obj = parsed as Record<string, unknown>;
    const rawName = typeof obj.name === 'string' ? obj.name : '';

    let variantsCandidate: unknown;
    if (obj.variants !== undefined) {
      variantsCandidate = obj.variants;
    } else if (obj.tokens !== undefined) {
      if (obj.baseScheme !== 'light' && obj.baseScheme !== 'dark') {
        return { ok: false, errorCode: 'invalid_base_scheme' };
      }
      const singleCheck = validateTokenObject(obj.tokens, 'tokens');
      if (!singleCheck.ok) return singleCheck;
      variantsCandidate =
        obj.baseScheme === 'light'
          ? {
              light: singleCheck.cleanTokens,
              dark: deriveComplementaryPalette(singleCheck.cleanTokens, 'dark'),
            }
          : {
              light: deriveComplementaryPalette(singleCheck.cleanTokens, 'light'),
              dark: singleCheck.cleanTokens,
            };
    } else {
      return { ok: false, errorCode: 'invalid_token', invalidField: 'variants' };
    }

    const checked = validateDualThemeFields(rawName, variantsCandidate);
    if (!checked.ok) return checked;

    const existingIds = new Set(this.customThemes.map((item) => item.id));
    const candidateId =
      typeof obj.id === 'string' &&
      /^custom-[a-z0-9][a-z0-9_-]{0,55}$/.test(obj.id) &&
      !existingIds.has(obj.id)
        ? obj.id
        : slugifyThemeId(checked.cleanName, existingIds);

    const imported: CustomThemeDefinition = {
      id: candidateId,
      name: checked.cleanName,
      variants: checked.cleanVariants,
    };
    this.previewOverride = null;
    this.customThemes = [...this.customThemes, imported];
    this.activeThemeId = imported.id;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.onNotice?.({ kind: 'custom_theme_imported', name: imported.name });
    this.persistCustomThemesToStorage();
    void this.persistPreferencesToHost();
    return { ok: true, theme: imported };
  }

  setLocale(next: StudioLocale): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.locale = next;
    this.writeLocalPreferencesCache();
    this.i18n.applyLocale(next);
    void this.persistPreferencesToHost();
  }

  toggleLocale(): void {
    const next: StudioLocale = this.locale === 'zh-CN' ? 'en-US' : 'zh-CN';
    this.setLocale(next);
  }

  togglePureMonitorMode(): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.pureMonitorMode = !this.pureMonitorMode;
    void this.persistPreferencesToHost();
  }

  setPureMonitorMode(enabled: boolean): void {
    if (this.pureMonitorMode === enabled) return;
    this.togglePureMonitorMode();
  }

  async setMinimizeToTray(enabled: boolean): Promise<void> {
    this.captureAuthoritativeBaselineIfNeeded();
    const prevEnabled = this.minimizeToTray;
    const rollbackFallback = this.lastAuthoritativePrefs ?? {
      ...this.toPreferencesDto(),
      minimizeToTray: prevEnabled,
    };
    this.minimizeToTray = enabled;
    if (!this.transport) return;
    const seq = ++this.prefsWriteSeq;
    const payloadSig = serializePreferencesSignature(this.toPreferencesDto());
    this.inFlightPayloadSigs.add(payloadSig);
    this.prefsWritesInFlight += 1;
    try {
      const synced = await this.transport.setMinimizeToTray(enabled);
      if (seq === this.prefsWriteSeq) {
        this.lastError = null;
        this.lastAppliedPrefsSignature = null;
        this.applyPreferences(synced);
      }
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'TRAY_PREF', normalized.message);
      if (seq === this.prefsWriteSeq) {
        this.rollbackAfterHostWriteFailure(rollbackFallback, normalized);
      }
    } finally {
      this.prefsWritesInFlight = Math.max(0, this.prefsWritesInFlight - 1);
      this.flushDeferredBroadcastIfIdle();
    }
  }

  setLaunchAtLogin(enabled: boolean): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.launchAtLogin = enabled;
    void this.persistPreferencesToHost();
  }

  setPopoverPinned(pinned: boolean): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.popoverPinned = pinned;
    void this.persistPreferencesToHost();
  }

  setPopoverAutoHideOnBlur(enabled: boolean): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.popoverAutoHideOnBlur = enabled;
    void this.persistPreferencesToHost();
  }

  setCommunityDefaultRegion(region: CommunityRegion): void {
    this.communityDefaultRegion = region;
    if (this.transport?.storageSetKvEntry) {
      void this.transport
        .storageSetKvEntry(KV_KEY_COMMUNITY_DEFAULT_REGION, 'community', region)
        .catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logs.push(
            'WARN',
            'THEME',
            `storageSetKvEntry(community.default_region) failed: ${normalized.message}`,
          );
        });
    }
  }

  setAutoReconnectOnWake(enabled: boolean): void {
    this.autoReconnectOnWake = enabled;
    void this.persistPreferencesToHost();
  }

  setAmbientEffect(effect: AmbientVisualEffect): void {
    if (!isAmbientVisualEffect(effect) || this.ambientEffect === effect) return;
    this.ambientEffect = effect;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  setAmbientEffectIntensity(intensity: AmbientEffectIntensity): void {
    if (!isAmbientEffectIntensity(intensity) || this.ambientEffectIntensity === intensity) return;
    this.ambientEffectIntensity = intensity;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  setFestiveEasterEggsEnabled(enabled: boolean): void {
    if (this.festiveEasterEggsEnabled === enabled) return;
    this.festiveEasterEggsEnabled = enabled;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  setNotificationsEnabled(enabled: boolean): void {
    if (this.notifications.enabled === enabled) return;
    this.notifications = {
      ...cloneNotificationPrefs(this.notifications),
      enabled,
    };
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  setNotificationCategory(
    category: keyof NotificationCategoryPreferencesDto,
    enabled: boolean,
  ): void {
    if (this.notifications.categories[category] === enabled) return;
    const next = cloneNotificationPrefs(this.notifications);
    next.categories[category] = enabled;
    this.notifications = next;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  /**
   * 启动挂载后执行一次深夜伴听 / 节日问候检查，经 Rust 单通道发送系统原生通知：
   * 严格按自然日 `YYYY-MM-DD:<id>` 去重，同日最多触发一次，不再在页面内渲染常驻横幅。
   */
  async maybeDispatchTemporalGreeting(
    transport: StudioTransport,
    messages: Messages = this.i18n.m,
    now: Date = new Date(),
  ): Promise<NotificationDispatchResultDto | null> {
    const greetingId = resolveTemporalGreetingId(now);
    this.temporalGreetingId = greetingId;
    if (!greetingId) {
      return null;
    }

    if (!this.notifications.enabled) {
      return {
        sent: false,
        permission: 'granted',
        skipReason: 'disabledByUser',
        errorMessage: null,
      };
    }

    if (!this.notifications.categories.careGreetings) {
      return {
        sent: false,
        permission: 'granted',
        skipReason: 'categoryDisabled',
        errorMessage: null,
      };
    }

    const dedupeKey = `${formatLocalDateKey(now)}:${greetingId}`;
    if (this.notifications.lastGreetingNoticeKey === dedupeKey) {
      return {
        sent: false,
        permission: 'granted',
        skipReason: 'alreadyShownToday',
        errorMessage: null,
      };
    }

    const greeting = messages.easterEggs.greetings[greetingId];
    try {
      const result = await transport.sendSystemNotification({
        category: 'careGreetings',
        title: greeting.badge,
        body: greeting.message,
        dedupeKey,
        cooldownMs: null,
      });
      if (result.sent || result.skipReason === 'alreadyShownToday') {
        const next = cloneNotificationPrefs(this.notifications);
        next.lastGreetingNoticeKey = dedupeKey;
        this.notifications = next;
        this.writeLocalPreferencesCache();
      } else if (result.errorMessage) {
        this.logs.push(
          'WARN',
          'NOTIFICATIONS',
          `Temporal greeting skipped (${result.skipReason ?? 'unknown'}): ${result.errorMessage}`,
        );
      }
      return result;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'NOTIFICATIONS', `Temporal greeting failed: ${normalized.message}`);
      return {
        sent: false,
        permission: 'unsupported',
        skipReason: 'pluginError',
        errorMessage: normalized.message,
      };
    }
  }
  setCustomAssistantAvatar(dataUrl: string | null): boolean {
    this.avatarErrorCode = null;
    if (dataUrl !== null && !isValidAvatarDataUrl(dataUrl)) {
      this.avatarErrorCode = 'invalid_data_url';
      return false;
    }
    this.customAssistantAvatar = dataUrl;
    this.onNotice?.({ kind: 'avatar_updated', custom: dataUrl !== null });
    if (dataUrl === null) {
      if (this.transport?.storageDeleteAssetBlob) {
        void this.transport.storageDeleteAssetBlob('assistant_avatar', null).catch((err) => {
          const normalized = normalizeCommandError(err);
          this.logs.push('WARN', 'AVATAR', `delete avatar blob failed: ${normalized.message}`);
        });
      }
    } else if (this.transport?.storagePutAssetBlob) {
      void this.transport
        .storagePutAssetBlob(ASSISTANT_AVATAR_BLOB_ID, 'assistant_avatar', dataUrl)
        .catch((err) => {
          const normalized = normalizeCommandError(err);
          const reason =
            typeof normalized.details?.reason === 'string' ? normalized.details.reason : '';
          this.avatarErrorCode =
            reason === 'storage_blob_too_large' ? 'file_too_large' : 'storage_write_failed';
          this.logs.push('WARN', 'AVATAR', `put avatar blob failed: ${normalized.message}`);
        });
    }
    return true;
  }

  setAvatarErrorCode(code: AvatarErrorCode | null): void {
    this.avatarErrorCode = code;
  }

  handleGlobalKeydown = (event: KeyboardEvent): void => {
    if (isEditableEventTarget(event.target)) {
      return;
    }
    this.konamiIndex = advanceKonamiProgress(this.konamiIndex, event.key);
    if (this.konamiIndex >= KONAMI_SEQUENCE.length) {
      this.konamiIndex = 0;
      this.overdriveUnlocked = true;
      this.selectTheme('vdsf-overdrive');
      this.onKonamiUnlocked?.();
      this.logs.push('INFO', 'EASTER_EGG', 'Konami verified -> unlocked vdsf-overdrive');
    }

    const { nextBuffer, matched } = advanceSecretKeywordBuffer(this.secretKeywordBuffer, event.key);
    this.secretKeywordBuffer = nextBuffer;
    if (matched) {
      this.onSecretKeyword?.(matched);
    }
  };

  tapBrandBadge(): void {
    const now = Date.now();
    if (now - this.badgeTapWindowStart > BADGE_TAP_WINDOW_MS) {
      this.badgeTapCount = 0;
      this.badgeTapWindowStart = now;
    }
    this.badgeTapCount += 1;
    if (this.badgeTapCount >= BADGE_TAP_TRIGGER_COUNT) {
      this.badgeTapCount = 0;
      const nextIndex = this.quoteCursor % SECRET_ACOUSTIC_QUOTE_COUNT;
      this.secretQuoteIndex = nextIndex;
      this.quoteCursor += 1;
      this.onSecretQuote?.(nextIndex);
      this.logs.push('INFO', 'EASTER_EGG', `Brand badge quote #${nextIndex + 1}`);
    }
  }

  dismissSecretQuote(): void {
    this.secretQuoteIndex = null;
  }
}
