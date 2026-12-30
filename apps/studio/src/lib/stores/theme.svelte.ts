import {
  BUILTIN_THEME_PALETTES,
  COMMUNITY_REGIONS,
  createDefaultNotificationPreferences,
} from '../constants';
import {
  advanceKonamiProgress,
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
  LOCALE_STORAGE_KEY,
  type Messages,
  type StudioLocale,
  type StudioWindowKind,
} from '../i18n';
import { isValidAvatarDataUrl } from '../mascot-avatar';
import { normalizeCommandError, type StudioTransport } from '../transport';
import {
  type ActionNotice,
  type AssistantMood,
  type AvatarErrorCode,
  type CommunityRegion,
  type CustomThemeDefinition,
  type CustomThemeTokens,
  isCustomThemeDefinition,
  isCustomThemeTokens,
  isNotificationPreferencesDto,
  isValidHexColor,
  type NavSection,
  type NotificationCategoryPreferencesDto,
  type NotificationDispatchResultDto,
  type NotificationPreferencesDto,
  type StudioSnapshotDto,
  type StudioThemeId,
  type TemporalGreetingId,
  type ThemeBaseScheme,
  type VisualPreferencesDto,
} from '../types';
import type { LogsStore } from './logs.svelte';

const STORAGE_KEYS = {
  theme: 'mm3a-studio:theme',
  activeThemeId: 'mm3a-studio:active-theme-id',
  followSystem: 'mm3a-studio:follow-system',
  customThemes: 'mm3a-studio:custom-themes',
  locale: LOCALE_STORAGE_KEY,
  overdriveUnlocked: 'mm3a-studio:overdrive-unlocked',
  pureMonitorMode: 'mm3a-studio:pure-monitor',
  popoverPinned: 'mm3a-studio:popover-pinned',
  popoverAutoHideOnBlur: 'mm3a-studio:popover-auto-hide',
  notifications: 'mm3a-studio:notifications',
  communityDefaultRegion: 'mm3a-studio:community-region',
  assistantAvatar: 'mm3a-studio:assistant-avatar',
} as const;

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
    return 'dark';
  }
  const lightMatch = window.matchMedia(SYSTEM_LIGHT_MEDIA_QUERY);
  const darkMatch = window.matchMedia(SYSTEM_DARK_MEDIA_QUERY);
  if (lightMatch.matches && !darkMatch.matches) {
    return 'light';
  }
  return 'dark';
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

function readStorage(key: string): string | null {
  if (typeof window === 'undefined') return null;
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string | null): { ok: boolean; quotaExceeded: boolean } {
  if (typeof window === 'undefined') return { ok: true, quotaExceeded: false };
  try {
    if (value === null) {
      window.localStorage.removeItem(key);
    } else {
      window.localStorage.setItem(key, value);
    }
    return { ok: true, quotaExceeded: false };
  } catch (err) {
    const isQuota =
      err instanceof DOMException &&
      (err.name === 'QuotaExceededError' || err.name === 'NS_ERROR_DOM_QUOTA_REACHED');
    return { ok: false, quotaExceeded: isQuota };
  }
}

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
  theme = $state<StudioThemeId>('starlight-monitor');
  activeThemeId = $state<string>('starlight-monitor');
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
  communityDefaultRegion = $state<CommunityRegion>('cn');
  customAssistantAvatar = $state<string | null>(null);
  avatarErrorCode = $state<AvatarErrorCode | null>(null);
  secretQuoteIndex = $state<number | null>(null);
  temporalGreetingId = $state<TemporalGreetingId | null>(resolveTemporalGreetingId());

  private previewOverride: { baseScheme: ThemeBaseScheme; tokens: CustomThemeTokens } | null = null;
  private transport: StudioTransport | null = null;
  private unlistenPrefs: (() => void) | null = null;
  private removeSystemSchemeListener: (() => void) | null = null;
  private removeStorageListener: (() => void) | null = null;
  private initGeneration = 0;
  private prefsWriteSeq = 0;
  private prefsWritesInFlight = 0;
  private konamiIndex = 0;
  private badgeTapCount = 0;
  private badgeTapWindowStart = 0;
  private quoteCursor = 0;
  private readonly logs: LogsStore;
  private readonly i18n: I18nStore;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly onSecretQuote?: (index: number) => void;
  private readonly onThemeApplied?: () => void;

  themeMeta = $derived(STUDIO_THEMES[this.theme]);
  activeCustomTheme = $derived(
    this.customThemes.find((item) => item.id === this.activeThemeId) ?? null,
  );

  constructor(options: {
    logs: LogsStore;
    i18n?: I18nStore;
    onNotice?: (notice: ActionNotice) => void;
    onSecretQuote?: (index: number) => void;
    onThemeApplied?: () => void;
  }) {
    this.logs = options.logs;
    this.i18n = options.i18n ?? defaultI18nStore;
    this.onNotice = options.onNotice;
    this.onSecretQuote = options.onSecretQuote;
    this.onThemeApplied = options.onThemeApplied;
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
    return (
      readStorage(STORAGE_KEYS.theme) !== null ||
      readStorage(STORAGE_KEYS.activeThemeId) !== null ||
      readStorage(STORAGE_KEYS.followSystem) !== null ||
      readStorage(STORAGE_KEYS.customThemes) !== null ||
      readStorage(STORAGE_KEYS.locale) !== null ||
      readStorage(STORAGE_KEYS.pureMonitorMode) !== null ||
      readStorage(STORAGE_KEYS.overdriveUnlocked) !== null ||
      readStorage(STORAGE_KEYS.popoverPinned) !== null ||
      readStorage(STORAGE_KEYS.popoverAutoHideOnBlur) !== null ||
      readStorage(STORAGE_KEYS.notifications) !== null
    );
  }

  private writeLocalPreferencesCache(): void {
    writeStorage(STORAGE_KEYS.theme, this.theme);
    writeStorage(STORAGE_KEYS.activeThemeId, this.activeThemeId);
    writeStorage(STORAGE_KEYS.followSystem, this.followSystem ? '1' : '0');
    writeStorage(STORAGE_KEYS.customThemes, JSON.stringify(this.customThemes));
    writeStorage(STORAGE_KEYS.locale, this.locale);
    writeStorage(STORAGE_KEYS.overdriveUnlocked, this.overdriveUnlocked ? '1' : '0');
    writeStorage(STORAGE_KEYS.pureMonitorMode, this.pureMonitorMode ? '1' : '0');
    writeStorage(STORAGE_KEYS.popoverPinned, this.popoverPinned ? '1' : '0');
    writeStorage(STORAGE_KEYS.popoverAutoHideOnBlur, this.popoverAutoHideOnBlur ? '1' : '0');
    writeStorage(STORAGE_KEYS.notifications, JSON.stringify(this.notifications));
  }

  private applyResolvedSystemTheme(persistHost = false): void {
    this.systemScheme = detectSystemColorScheme();
    const resolved = baseThemeForScheme(this.systemScheme);
    this.theme = resolved;
    this.activeThemeId = resolved;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    if (persistHost) {
      void this.persistPreferencesToHost();
    }
  }

  attachSystemSchemeListener(): void {
    if (typeof window === 'undefined') return;

    if (!this.removeSystemSchemeListener && typeof window.matchMedia === 'function') {
      const darkMedia = window.matchMedia(SYSTEM_DARK_MEDIA_QUERY);
      const handleMediaChange = () => {
        this.systemScheme = detectSystemColorScheme();
        if (this.followSystem) {
          this.applyResolvedSystemTheme(true);
        }
      };
      if (typeof darkMedia.addEventListener === 'function') {
        darkMedia.addEventListener('change', handleMediaChange);
        this.removeSystemSchemeListener = () =>
          darkMedia.removeEventListener('change', handleMediaChange);
      } else if (typeof darkMedia.addListener === 'function') {
        darkMedia.addListener(handleMediaChange);
        this.removeSystemSchemeListener = () => darkMedia.removeListener(handleMediaChange);
      }
    }

    if (!this.removeStorageListener) {
      const handleStorage = (event: StorageEvent) => {
        if (event.key !== STORAGE_KEYS.followSystem) return;
        const nextFollow = event.newValue !== '0';
        if (this.followSystem === nextFollow) return;
        this.followSystem = nextFollow;
        if (nextFollow) {
          this.previewOverride = null;
          this.applyResolvedSystemTheme(false);
        }
      };
      window.addEventListener('storage', handleStorage);
      this.removeStorageListener = () => window.removeEventListener('storage', handleStorage);
    }
  }

  setFollowSystem(enabled: boolean): void {
    this.previewOverride = null;
    this.followSystem = enabled;
    if (enabled) {
      this.applyResolvedSystemTheme(true);
      return;
    }
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
  }

  hydrateFromStorage(windowKind: StudioWindowKind = 'main'): void {
    const unlocked = readStorage(STORAGE_KEYS.overdriveUnlocked) === '1';
    this.overdriveUnlocked = unlocked;

    const rawCustomThemes = readStorage(STORAGE_KEYS.customThemes);
    if (rawCustomThemes) {
      try {
        const parsed: unknown = JSON.parse(rawCustomThemes);
        if (Array.isArray(parsed)) {
          this.customThemes = parsed.filter(isCustomThemeDefinition);
        }
      } catch {
        this.customThemes = [];
      }
    }

    const storedTheme = readStorage(STORAGE_KEYS.theme);
    const storedActiveId = readStorage(STORAGE_KEYS.activeThemeId);
    const storedFollowSystem = readStorage(STORAGE_KEYS.followSystem);
    const hasLegacyThemeChoice = storedTheme !== null || storedActiveId !== null;

    // 首次启动默认优先跟随系统明暗；若已存在旧版手动主题偏好则兼容保留手动选择。
    if (storedFollowSystem === '1') {
      this.followSystem = true;
    } else if (storedFollowSystem === '0') {
      this.followSystem = false;
    } else {
      this.followSystem = !hasLegacyThemeChoice;
    }

    this.systemScheme = detectSystemColorScheme();
    if (this.followSystem) {
      const resolved = baseThemeForScheme(this.systemScheme);
      this.theme = resolved;
      this.activeThemeId = resolved;
    } else {
      if (isValidThemeId(storedTheme) && (storedTheme !== 'vdsf-overdrive' || unlocked)) {
        this.theme = storedTheme;
      }

      if (storedActiveId && this.customThemes.some((item) => item.id === storedActiveId)) {
        this.activeThemeId = storedActiveId;
      } else if (
        isValidThemeId(storedActiveId) &&
        (storedActiveId !== 'vdsf-overdrive' || unlocked)
      ) {
        this.activeThemeId = storedActiveId;
        this.theme = storedActiveId;
      } else {
        this.activeThemeId = this.theme;
      }
    }

    const storedLocale = readStorage(STORAGE_KEYS.locale);
    if (isStudioLocale(storedLocale)) {
      this.locale = storedLocale;
    }
    this.pureMonitorMode = readStorage(STORAGE_KEYS.pureMonitorMode) === '1';
    const storedPinned = readStorage(STORAGE_KEYS.popoverPinned);
    if (storedPinned !== null) {
      this.popoverPinned = storedPinned !== '0';
    }
    const storedAutoHide = readStorage(STORAGE_KEYS.popoverAutoHideOnBlur);
    if (storedAutoHide !== null) {
      this.popoverAutoHideOnBlur = storedAutoHide === '1';
    }
    const rawNotifications = readStorage(STORAGE_KEYS.notifications);
    if (rawNotifications) {
      try {
        const parsed: unknown = JSON.parse(rawNotifications);
        if (isNotificationPreferencesDto(parsed)) {
          this.notifications = cloneNotificationPrefs(parsed);
        }
      } catch {
        this.notifications = createDefaultNotificationPreferences();
      }
    }
    const storedRegion = readStorage(STORAGE_KEYS.communityDefaultRegion);
    if (isCommunityRegion(storedRegion)) {
      this.communityDefaultRegion = storedRegion;
    }
    const avatar = readStorage(STORAGE_KEYS.assistantAvatar);
    this.customAssistantAvatar = avatar && isValidAvatarDataUrl(avatar) ? avatar : null;
    this.attachSystemSchemeListener();
    this.applyDocumentTheme();
    this.i18n.applyLocale(this.locale, windowKind);
  }

  applyPreferences(prefs: VisualPreferencesDto): void {
    this.overdriveUnlocked = prefs.overdriveUnlocked || this.overdriveUnlocked;
    this.customThemes = Array.isArray(prefs.customThemes)
      ? prefs.customThemes.filter(isCustomThemeDefinition)
      : [];

    const storedFollow = readStorage(STORAGE_KEYS.followSystem);
    if (storedFollow === '0') {
      this.followSystem = false;
    }

    const requestedActiveId = prefs.activeThemeId;
    const requestsCustomTheme = Boolean(
      requestedActiveId && this.customThemes.some((item) => item.id === requestedActiveId),
    );
    const requestsOverdrive =
      (requestedActiveId === 'vdsf-overdrive' || prefs.theme === 'vdsf-overdrive') &&
      this.overdriveUnlocked;

    if (this.followSystem && !requestsCustomTheme && !requestsOverdrive) {
      this.systemScheme = detectSystemColorScheme();
      const resolved = baseThemeForScheme(this.systemScheme);
      this.theme = resolved;
      this.activeThemeId = resolved;
    } else {
      if (requestsCustomTheme || requestsOverdrive) {
        this.followSystem = false;
      }
      const baseBuiltin =
        prefs.theme === 'vdsf-overdrive' && !this.overdriveUnlocked
          ? 'starlight-monitor'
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

    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.i18n.applyLocale(this.locale);
  }

  toPreferencesDto(): VisualPreferencesDto {
    const isCustomActive = this.customThemes.some((item) => item.id === this.activeThemeId);
    return {
      theme: this.theme,
      locale: this.locale,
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
    };
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.initGeneration;
    this.teardown();
    this.transport = transport;
    try {
      const unsub = await transport.subscribePreferences((prefs) => {
        if (gen !== this.initGeneration) return;
        // 避免快速连点主题/语言期间被前一次未落定的宿主广播回滚闪回。
        if (this.prefsWritesInFlight > 0) return;
        this.applyPreferences(prefs);
      });
      if (gen !== this.initGeneration) {
        unsub();
        return;
      }
      this.unlistenPrefs = unsub;
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'PREFS', `subscribePreferences failed: ${normalized.message}`);
    }
  }

  destroy(): void {
    this.initGeneration += 1;
    this.previewOverride = null;
    if (this.removeSystemSchemeListener) {
      this.removeSystemSchemeListener();
      this.removeSystemSchemeListener = null;
    }
    if (this.removeStorageListener) {
      this.removeStorageListener();
      this.removeStorageListener = null;
    }
    this.teardown();
  }

  private teardown(): void {
    if (this.unlistenPrefs) {
      this.unlistenPrefs();
      this.unlistenPrefs = null;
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
      ? ['starlight-monitor', 'sakura-sky', 'vdsf-overdrive']
      : ['starlight-monitor', 'sakura-sky'];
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
    void this.persistPreferencesToHost();
    return { ok: true, theme: imported };
  }

  setLocale(next: StudioLocale): void {
    this.locale = next;
    writeStorage(STORAGE_KEYS.locale, next);
    this.i18n.applyLocale(next);
    void this.persistPreferencesToHost();
  }

  toggleLocale(): void {
    const next: StudioLocale = this.locale === 'zh-CN' ? 'en-US' : 'zh-CN';
    this.setLocale(next);
  }

  togglePureMonitorMode(): void {
    this.pureMonitorMode = !this.pureMonitorMode;
    writeStorage(STORAGE_KEYS.pureMonitorMode, this.pureMonitorMode ? '1' : '0');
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
    writeStorage(STORAGE_KEYS.popoverPinned, pinned ? '1' : '0');
    void this.persistPreferencesToHost();
  }

  setPopoverAutoHideOnBlur(enabled: boolean): void {
    this.popoverAutoHideOnBlur = enabled;
    writeStorage(STORAGE_KEYS.popoverAutoHideOnBlur, enabled ? '1' : '0');
    void this.persistPreferencesToHost();
  }

  setCommunityDefaultRegion(region: CommunityRegion): void {
    this.communityDefaultRegion = region;
    writeStorage(STORAGE_KEYS.communityDefaultRegion, region);
  }

  setAutoReconnectOnWake(enabled: boolean): void {
    this.autoReconnectOnWake = enabled;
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
    const res = writeStorage(STORAGE_KEYS.assistantAvatar, dataUrl);
    if (!res.ok) {
      this.avatarErrorCode = res.quotaExceeded ? 'storage_quota_exceeded' : 'storage_write_failed';
      return false;
    }
    this.customAssistantAvatar = dataUrl;
    this.onNotice?.({ kind: 'avatar_updated', custom: dataUrl !== null });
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
      writeStorage(STORAGE_KEYS.overdriveUnlocked, '1');
      this.selectTheme('vdsf-overdrive');
      this.logs.push('INFO', 'EASTER_EGG', 'Konami verified -> unlocked vdsf-overdrive');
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
