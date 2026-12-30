import { readBootHint, writeBootHint } from '../boot-hint';
import {
  BUILTIN_THEME_PALETTES,
  COMMUNITY_REGIONS,
  createDefaultNotificationPreferences,
  DEFAULT_THEME_ID,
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
  type AssistantMood,
  type AvatarErrorCode,
  type CommunityRegion,
  type CustomThemeDefinition,
  type CustomThemeTokens,
  type GlassIntensity,
  type GlassSurfaceMode,
  isAmbientEffectIntensity,
  isAmbientVisualEffect,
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

function baseThemeForScheme(scheme: ThemeBaseScheme): StudioThemeId {
  return scheme === 'light' ? 'sakura-sky' : 'starlight-monitor';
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

function validateThemeFields(
  name: string,
  baseScheme: unknown,
  tokens: unknown,
):
  | { ok: true; cleanName: string; scheme: ThemeBaseScheme; cleanTokens: CustomThemeTokens }
  | { ok: false; errorCode: CustomThemeValidationErrorCode; invalidField?: string } {
  const cleanName = typeof name === 'string' ? name.trim() : '';
  if (cleanName.length < 1 || cleanName.length > 32) {
    return { ok: false, errorCode: 'invalid_name' };
  }
  if (baseScheme !== 'dark' && baseScheme !== 'light') {
    return { ok: false, errorCode: 'invalid_base_scheme' };
  }
  if (typeof tokens !== 'object' || tokens === null || Array.isArray(tokens)) {
    return { ok: false, errorCode: 'invalid_token', invalidField: 'tokens' };
  }
  const record = tokens as Record<string, unknown>;
  for (const [key] of TOKEN_TO_CSS_VAR) {
    if (!isValidHexColor(record[key])) {
      return { ok: false, errorCode: 'invalid_token', invalidField: key };
    }
  }
  if (!isCustomThemeTokens(tokens)) {
    return { ok: false, errorCode: 'invalid_token' };
  }
  return {
    ok: true,
    cleanName,
    scheme: baseScheme,
    cleanTokens: {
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

export class ThemeStore {
  theme = $state<StudioThemeId>(DEFAULT_THEME_ID);
  activeThemeId = $state<string>(DEFAULT_THEME_ID);
  followSystem = $state<boolean>(true);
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
  communityDefaultRegion = $state<CommunityRegion>('cn');
  customAssistantAvatar = $state<string | null>(null);
  avatarErrorCode = $state<AvatarErrorCode | null>(null);
  secretQuoteIndex = $state<number | null>(null);
  temporalGreetingId = $state<TemporalGreetingId | null>(resolveTemporalGreetingId());

  private previewOverride: { baseScheme: ThemeBaseScheme; tokens: CustomThemeTokens } | null = null;
  private transport: StudioTransport | null = null;
  private windowKind: StudioWindowKind = 'main';
  private unlistenPrefs: (() => void) | null = null;
  private unlistenSystemTheme: (() => void) | null = null;
  private unlistenStorageChanged: (() => void) | null = null;
  private removeSystemSchemeListener: (() => void) | null = null;
  private initGeneration = 0;
  private systemSchemeSyncSeq = 0;
  private hostSystemSchemeAuthoritative = false;
  private prefsWriteSeq = 0;
  private prefsWritesInFlight = 0;
  private konamiIndex = 0;
  private secretKeywordBuffer = '';
  private badgeTapCount = 0;
  private badgeTapWindowStart = 0;
  private quoteCursor = 0;
  private readonly logs: LogsStore;
  private readonly i18n: I18nStore;
  private readonly onNotice?: (notice: ActionNotice) => void;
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
  activeCustomTheme = $derived(
    this.customThemes.find((item) => item.id === this.activeThemeId) ?? null,
  );

  constructor(options: {
    logs: LogsStore;
    i18n?: I18nStore;
    useHostSystemColorScheme?: () => boolean;
    onNotice?: (notice: ActionNotice) => void;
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

  getActivePalette(): { baseScheme: ThemeBaseScheme; tokens: CustomThemeTokens } {
    if (this.activeCustomTheme) {
      return {
        baseScheme: this.activeCustomTheme.baseScheme,
        tokens: { ...this.activeCustomTheme.tokens },
      };
    }
    const preset = BUILTIN_THEME_PALETTES[this.theme];
    return {
      baseScheme: preset.baseScheme,
      tokens: { ...preset.tokens },
    };
  }

  applyDocumentTheme(): void {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;

    const customSource =
      this.previewOverride ??
      (this.activeCustomTheme
        ? { baseScheme: this.activeCustomTheme.baseScheme, tokens: this.activeCustomTheme.tokens }
        : null);

    if (customSource && isCustomThemeTokens(customSource.tokens)) {
      const baseTheme = baseThemeForScheme(customSource.baseScheme);
      const isLight = customSource.baseScheme === 'light';
      root.dataset.theme = baseTheme;
      root.classList.toggle('dark', !isLight);
      root.style.colorScheme = isLight ? 'light' : 'dark';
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
      root.style.setProperty('--color-studio-on-accent', isLight ? '#ffffff' : '#090c13');
      this.onThemeApplied?.();
      return;
    }

    for (const cssVar of ALL_MANAGED_CSS_VARS) {
      root.style.removeProperty(cssVar);
    }
    root.dataset.theme = this.theme;
    const isLight = this.theme === 'sakura-sky';
    root.classList.toggle('dark', !isLight);
    root.style.colorScheme = isLight ? 'light' : 'dark';
    this.onThemeApplied?.();
  }

  /** 在设置页主题工坊中启用实时所见即所得预览（未点击保存时不落盘）。 */
  previewCustomTheme(baseScheme: ThemeBaseScheme, tokens: CustomThemeTokens): void {
    if (!isCustomThemeTokens(tokens)) return;
    this.previewOverride = { baseScheme, tokens: { ...tokens } };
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

  private writeLocalPreferencesCache(): void {
    writeBootHint({
      theme: this.theme,
      followSystem: this.followSystem,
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
        this.customThemes.map((item) => ({ ...item, tokens: { ...item.tokens } })),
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

  private applyResolvedScheme(
    scheme: ThemeBaseScheme,
    persistHost = false,
    immediateGlass = false,
  ): void {
    this.systemScheme = scheme;
    const resolved = baseThemeForScheme(scheme);
    this.theme = resolved;
    this.activeThemeId = resolved;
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
   * 并在当前处于跟随系统模式时同步更新 DOM 与双层玻璃。
   */
  async syncSystemColorSchemeFromHost(
    options: { persistHost?: boolean; immediateGlass?: boolean } = {},
  ): Promise<ThemeBaseScheme> {
    const persistHost = options.persistHost ?? false;
    const immediateGlass = options.immediateGlass ?? false;
    const transport = this.transport;
    if (!this.canUseHostSystemColorScheme(transport) || !transport?.getSystemColorScheme) {
      const fallback = detectSystemColorScheme();
      if (this.followSystem) {
        this.applyResolvedScheme(fallback, persistHost, immediateGlass);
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
      if (this.followSystem) {
        this.applyResolvedScheme(scheme, persistHost, immediateGlass);
      }
      return scheme;
    } catch (err) {
      if (seq !== this.systemSchemeSyncSeq) {
        return this.systemScheme;
      }
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'THEME', `getSystemColorScheme failed: ${normalized.message}`);
      const fallback = detectSystemColorScheme();
      if (this.followSystem) {
        this.applyResolvedScheme(fallback, persistHost, immediateGlass);
      }
      return fallback;
    }
  }

  attachSystemSchemeListener(): void {
    if (typeof window === 'undefined') return;

    if (!this.removeSystemSchemeListener && typeof window.matchMedia === 'function') {
      const darkMedia = window.matchMedia(SYSTEM_DARK_MEDIA_QUERY);
      const handleMediaChange = () => {
        // 手动锁定主题时，macOS NSWindow.setAppearance 会污染 WKWebView matchMedia，
        // 仅在 followSystem 开启时响应系统外观变化。
        if (!this.followSystem) {
          return;
        }
        if (this.canUseHostSystemColorScheme()) {
          void this.syncSystemColorSchemeFromHost({
            persistHost: this.windowKind === 'main',
            immediateGlass: true,
          });
          return;
        }
        this.applyResolvedScheme(detectSystemColorScheme(), this.windowKind === 'main');
      };
      if (typeof darkMedia.addEventListener === 'function') {
        darkMedia.addEventListener('change', handleMediaChange);
        this.removeSystemSchemeListener = () =>
          darkMedia.removeEventListener('change', handleMediaChange);
      }
    }
  }

  setFollowSystem(enabled: boolean): void {
    this.previewOverride = null;
    this.followSystem = enabled;
    if (enabled) {
      if (this.canUseHostSystemColorScheme()) {
        this.writeLocalPreferencesCache();
        // 先立即通知原生玻璃解除 window.set_theme(None)，同时以宿主真实 OS 外观解析主题并持久化。
        this.onThemeApplied?.(true);
        void this.syncSystemColorSchemeFromHost({ persistHost: true, immediateGlass: true });
        return;
      }
      this.applyResolvedScheme(detectSystemColorScheme(), true, true);
      return;
    }
    this.systemSchemeSyncSeq += 1;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.onThemeApplied?.(true);
    void this.persistPreferencesToHost();
  }

  hydrateFromStorage(windowKind: StudioWindowKind = 'main'): void {
    this.windowKind = windowKind;
    const hint = readBootHint();
    this.followSystem = hint?.followSystem ?? true;
    this.systemScheme = detectSystemColorScheme();
    if (this.followSystem) {
      const resolved = baseThemeForScheme(this.systemScheme);
      this.theme = resolved;
      this.activeThemeId = resolved;
    } else if (hint && isValidThemeId(hint.theme)) {
      if (hint.theme === 'vdsf-overdrive') {
        this.overdriveUnlocked = true;
      }
      this.theme = hint.theme;
      this.activeThemeId = hint.theme;
    } else {
      this.activeThemeId = this.theme;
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
    const prevFollow = this.followSystem;
    this.overdriveUnlocked = prefs.overdriveUnlocked || this.overdriveUnlocked;
    if (Array.isArray(prefs.customThemes) && prefs.customThemes.length > 0) {
      this.customThemes = prefs.customThemes.filter(isCustomThemeDefinition);
    } else if (Array.isArray(prefs.customThemes) && this.customThemes.length === 0) {
      this.customThemes = [];
    }

    if (typeof prefs.followSystem === 'boolean') {
      this.followSystem = prefs.followSystem;
    }

    const requestedActiveId = prefs.activeThemeId;
    const requestsCustomTheme = Boolean(
      requestedActiveId && this.customThemes.some((item) => item.id === requestedActiveId),
    );
    const requestsOverdrive =
      (requestedActiveId === 'vdsf-overdrive' || prefs.theme === 'vdsf-overdrive') &&
      this.overdriveUnlocked;

    if (this.followSystem && !requestsCustomTheme && !requestsOverdrive) {
      if (!this.hostSystemSchemeAuthoritative) {
        this.systemScheme = detectSystemColorScheme();
      }
      const resolved = baseThemeForScheme(this.systemScheme);
      this.theme = resolved;
      this.activeThemeId = resolved;
      if (!prevFollow && this.canUseHostSystemColorScheme()) {
        void this.syncSystemColorSchemeFromHost({ persistHost: false, immediateGlass: true });
      }
    } else {
      if (requestsCustomTheme || requestsOverdrive) {
        this.followSystem = false;
      }
      const baseBuiltin =
        prefs.theme === 'vdsf-overdrive' && !this.overdriveUnlocked
          ? DEFAULT_THEME_ID
          : prefs.theme;
      this.theme = baseBuiltin;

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
    }

    this.locale = isStudioLocale(prefs.locale) ? prefs.locale : DEFAULT_LOCALE;
    this.pureMonitorMode = prefs.pureMonitorMode;
    this.minimizeToTray = prefs.minimizeToTray;
    this.launchAtLogin = prefs.launchAtLogin;
    this.autoReconnectOnWake = prefs.autoReconnectOnWake;
    this.popoverPinned = prefs.popoverPinned ?? true;
    this.popoverAutoHideOnBlur = prefs.popoverAutoHideOnBlur ?? false;
    this.notifications = isNotificationPreferencesDto(prefs.notifications)
      ? cloneNotificationPrefs(prefs.notifications)
      : createDefaultNotificationPreferences();
    this.ambientEffect = isAmbientVisualEffect(prefs.ambientEffect) ? prefs.ambientEffect : 'off';
    this.ambientEffectIntensity = isAmbientEffectIntensity(prefs.ambientEffectIntensity)
      ? prefs.ambientEffectIntensity
      : 'balanced';
    this.festiveEasterEggsEnabled =
      typeof prefs.festiveEasterEggsEnabled === 'boolean' ? prefs.festiveEasterEggsEnabled : true;
    this.glassMode =
      prefs.glassMode === 'off' || prefs.glassMode === 'frosted' || prefs.glassMode === 'liquid'
        ? prefs.glassMode
        : 'liquid';
    this.glassIntensity =
      prefs.glassIntensity === 'subtle' ||
      prefs.glassIntensity === 'balanced' ||
      prefs.glassIntensity === 'vivid'
        ? prefs.glassIntensity
        : 'balanced';

    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.i18n.applyLocale(this.locale);
    this.onGlassPreferencesSynced?.(this.glassMode, this.glassIntensity);
  }

  toPreferencesDto(): VisualPreferencesDto {
    const isCustomActive = this.customThemes.some((item) => item.id === this.activeThemeId);
    return {
      theme: this.theme,
      locale: this.locale,
      followSystem: this.followSystem,
      activeThemeId: isCustomActive ? this.activeThemeId : this.theme,
      customThemes: this.customThemes.map((item) => ({
        ...item,
        tokens: { ...item.tokens },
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
    };
  }

  setGlassPreferences(mode: GlassSurfaceMode, intensity: GlassIntensity): void {
    if (this.glassMode === mode && this.glassIntensity === intensity) return;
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
      tasks.push(
        transport
          .storageGetKvNamespace('community')
          .then((entries) => {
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
          }),
      );
    }
    if ((scope === 'all' || scope === 'theme') && transport.storageGetKvNamespace) {
      tasks.push(
        transport
          .storageGetKvNamespace('theme')
          .then((entries) => {
            const found = entries.find((e) => e.key === KV_KEY_CUSTOM_THEMES);
            if (found && Array.isArray(found.value)) {
              this.customThemes = found.value.filter(isCustomThemeDefinition);
              this.applyDocumentTheme();
            }
          })
          .catch((err) => {
            const normalized = normalizeCommandError(err);
            this.logs.push('WARN', 'THEME', `reload custom themes failed: ${normalized.message}`);
          }),
      );
    }
    if ((scope === 'all' || scope === 'avatar') && transport.storageGetAssetBlobDataUrl) {
      tasks.push(
        transport
          .storageGetAssetBlobDataUrl('assistant_avatar')
          .then((dataUrl) => {
            this.customAssistantAvatar = dataUrl && isValidAvatarDataUrl(dataUrl) ? dataUrl : null;
          })
          .catch((err) => {
            const normalized = normalizeCommandError(err);
            this.logs.push(
              'WARN',
              'THEME',
              `reload assistant avatar failed: ${normalized.message}`,
            );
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
          // 避免快速连点主题/语言期间被前一次未落定的宿主广播回滚闪回。
          if (this.prefsWritesInFlight > 0) return;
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
              if (!this.followSystem) return;
              this.hostSystemSchemeAuthoritative = true;
              this.applyResolvedScheme(scheme, this.windowKind === 'main', true);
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
    this.hostSystemSchemeAuthoritative = false;
    this.previewOverride = null;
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

  async persistPreferencesToHost(): Promise<void> {
    if (!this.transport) return;
    const seq = ++this.prefsWriteSeq;
    const payload = this.toPreferencesDto();
    this.prefsWritesInFlight += 1;
    try {
      const synced = await this.transport.setVisualPreferences(payload);
      if (seq === this.prefsWriteSeq) {
        this.applyPreferences(synced);
      }
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'PREFS', `setVisualPreferences failed: ${normalized.message}`);
    } finally {
      this.prefsWritesInFlight = Math.max(0, this.prefsWritesInFlight - 1);
    }
  }

  /** 统一主题选择入口：支持任意内置主题 ID 或用户自定义主题 ID（手动选择自动退出跟随系统模式）。 */
  selectTheme(id: string): boolean {
    this.previewOverride = null;
    if (isValidThemeId(id)) {
      this.followSystem = false;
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
    this.followSystem = false;
    this.theme = baseThemeForScheme(found.baseScheme);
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
    baseScheme: ThemeBaseScheme;
    tokens: CustomThemeTokens;
  }): CustomThemeMutationResult {
    const checked = validateThemeFields(input.name, input.baseScheme, input.tokens);
    if (!checked.ok) return checked;

    const existingIds = new Set(this.customThemes.map((item) => item.id));
    const created: CustomThemeDefinition = {
      id: slugifyThemeId(checked.cleanName, existingIds),
      name: checked.cleanName,
      baseScheme: checked.scheme,
      tokens: checked.cleanTokens,
    };
    this.previewOverride = null;
    this.followSystem = false;
    this.customThemes = [...this.customThemes, created];
    this.theme = baseThemeForScheme(created.baseScheme);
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
        baseScheme: def.baseScheme,
        tokens: def.tokens,
      });
    }
    const checked = validateThemeFields(def.name, def.baseScheme, def.tokens);
    if (!checked.ok) return checked;

    const updated: CustomThemeDefinition = {
      id: def.id,
      name: checked.cleanName,
      baseScheme: checked.scheme,
      tokens: checked.cleanTokens,
    };
    this.previewOverride = null;
    this.customThemes = this.customThemes.map((item, i) => (i === idx ? updated : item));
    if (this.activeThemeId === updated.id) {
      this.theme = baseThemeForScheme(updated.baseScheme);
    }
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
      const fallback = baseThemeForScheme(target.baseScheme);
      this.theme = fallback;
      this.activeThemeId = fallback;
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
      schemaVersion: '1.0.0',
      id: target.id,
      name: target.name,
      baseScheme: target.baseScheme,
      tokens: target.tokens,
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
    const checked = validateThemeFields(
      typeof obj.name === 'string' ? obj.name : '',
      obj.baseScheme,
      obj.tokens,
    );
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
      baseScheme: checked.scheme,
      tokens: checked.cleanTokens,
    };
    this.previewOverride = null;
    this.followSystem = false;
    this.customThemes = [...this.customThemes, imported];
    this.theme = baseThemeForScheme(imported.baseScheme);
    this.activeThemeId = imported.id;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.onNotice?.({ kind: 'custom_theme_imported', name: imported.name });
    this.persistCustomThemesToStorage();
    void this.persistPreferencesToHost();
    return { ok: true, theme: imported };
  }

  setLocale(next: StudioLocale): void {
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
    this.pureMonitorMode = !this.pureMonitorMode;
    void this.persistPreferencesToHost();
  }

  setPureMonitorMode(enabled: boolean): void {
    if (this.pureMonitorMode === enabled) return;
    this.togglePureMonitorMode();
  }

  async setMinimizeToTray(enabled: boolean): Promise<void> {
    this.minimizeToTray = enabled;
    if (!this.transport) return;
    const seq = ++this.prefsWriteSeq;
    this.prefsWritesInFlight += 1;
    try {
      const synced = await this.transport.setMinimizeToTray(enabled);
      if (seq === this.prefsWriteSeq) {
        this.applyPreferences(synced);
      }
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'TRAY_PREF', normalized.message);
    } finally {
      this.prefsWritesInFlight = Math.max(0, this.prefsWritesInFlight - 1);
    }
  }

  setLaunchAtLogin(enabled: boolean): void {
    this.launchAtLogin = enabled;
    void this.persistPreferencesToHost();
  }

  setPopoverPinned(pinned: boolean): void {
    this.popoverPinned = pinned;
    void this.persistPreferencesToHost();
  }

  setPopoverAutoHideOnBlur(enabled: boolean): void {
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
