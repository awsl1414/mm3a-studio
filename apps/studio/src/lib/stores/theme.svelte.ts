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
  type StudioLocale,
  type StudioWindowKind,
} from '../i18n';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  ActionNotice,
  AssistantMood,
  AvatarErrorCode,
  NavSection,
  StudioSnapshotDto,
  StudioThemeId,
  TemporalGreetingId,
  VisualPreferencesDto,
} from '../types';
import type { LogsStore } from './logs.svelte';

const STORAGE_KEYS = {
  theme: 'mm3a-studio:theme',
  locale: LOCALE_STORAGE_KEY,
  overdriveUnlocked: 'mm3a-studio:overdrive-unlocked',
  pureMonitorMode: 'mm3a-studio:pure-monitor',
  assistantAvatar: 'mm3a-studio:assistant-avatar',
} as const;

const VALID_AVATAR_DATA_URL =
  /^data:image\/(png|jpeg|jpg|webp|svg\+xml);base64,[A-Za-z0-9+/=\s]+$/i;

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

export class ThemeStore {
  theme = $state<StudioThemeId>('starlight-monitor');
  locale = $state<StudioLocale>(DEFAULT_LOCALE);
  overdriveUnlocked = $state(false);
  pureMonitorMode = $state(false);
  minimizeToTray = $state(true);
  launchAtLogin = $state(false);
  autoReconnectOnWake = $state(true);
  customAssistantAvatar = $state<string | null>(null);
  avatarErrorCode = $state<AvatarErrorCode | null>(null);
  secretQuoteIndex = $state<number | null>(null);
  temporalGreetingId = $state<TemporalGreetingId | null>(resolveTemporalGreetingId());
  temporalGreetingDismissed = $state(false);

  private transport: StudioTransport | null = null;
  private unlistenPrefs: (() => void) | null = null;
  private initGeneration = 0;
  private konamiIndex = 0;
  private badgeTapCount = 0;
  private badgeTapWindowStart = 0;
  private quoteCursor = 0;
  private readonly logs: LogsStore;
  private readonly i18n: I18nStore;
  private readonly onNotice?: (notice: ActionNotice) => void;

  themeMeta = $derived(STUDIO_THEMES[this.theme]);

  constructor(options: {
    logs: LogsStore;
    i18n?: I18nStore;
    onNotice?: (notice: ActionNotice) => void;
  }) {
    this.logs = options.logs;
    this.i18n = options.i18n ?? defaultI18nStore;
    this.onNotice = options.onNotice;
  }

  deriveMood(activeSection: NavSection, snapshot: StudioSnapshotDto): AssistantMood {
    return deriveAssistantMood({
      theme: this.theme,
      activeSection,
      snapshot,
    });
  }

  applyDocumentTheme(): void {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    root.dataset.theme = this.theme;
    const isLight = this.theme === 'sakura-sky';
    root.classList.toggle('dark', !isLight);
    root.style.colorScheme = isLight ? 'light' : 'dark';
  }

  hasStoredVisualPreferences(): boolean {
    return (
      readStorage(STORAGE_KEYS.theme) !== null ||
      readStorage(STORAGE_KEYS.locale) !== null ||
      readStorage(STORAGE_KEYS.pureMonitorMode) !== null ||
      readStorage(STORAGE_KEYS.overdriveUnlocked) !== null
    );
  }

  hydrateFromStorage(windowKind: StudioWindowKind = 'main'): void {
    const unlocked = readStorage(STORAGE_KEYS.overdriveUnlocked) === '1';
    this.overdriveUnlocked = unlocked;
    const storedTheme = readStorage(STORAGE_KEYS.theme);
    if (isValidThemeId(storedTheme) && (storedTheme !== 'vdsf-overdrive' || unlocked)) {
      this.theme = storedTheme;
    }
    const storedLocale = readStorage(STORAGE_KEYS.locale);
    if (isStudioLocale(storedLocale)) {
      this.locale = storedLocale;
    }
    this.pureMonitorMode = readStorage(STORAGE_KEYS.pureMonitorMode) === '1';
    const avatar = readStorage(STORAGE_KEYS.assistantAvatar);
    this.customAssistantAvatar = avatar && VALID_AVATAR_DATA_URL.test(avatar) ? avatar : null;
    this.applyDocumentTheme();
    this.i18n.applyLocale(this.locale, windowKind);
  }

  applyPreferences(prefs: VisualPreferencesDto): void {
    this.overdriveUnlocked = prefs.overdriveUnlocked || this.overdriveUnlocked;
    this.theme =
      prefs.theme === 'vdsf-overdrive' && !this.overdriveUnlocked
        ? 'starlight-monitor'
        : prefs.theme;
    this.locale = isStudioLocale(prefs.locale) ? prefs.locale : DEFAULT_LOCALE;
    this.pureMonitorMode = prefs.pureMonitorMode;
    this.minimizeToTray = prefs.minimizeToTray;
    this.launchAtLogin = prefs.launchAtLogin;
    this.autoReconnectOnWake = prefs.autoReconnectOnWake;
    writeStorage(STORAGE_KEYS.theme, this.theme);
    writeStorage(STORAGE_KEYS.locale, this.locale);
    writeStorage(STORAGE_KEYS.overdriveUnlocked, this.overdriveUnlocked ? '1' : '0');
    writeStorage(STORAGE_KEYS.pureMonitorMode, this.pureMonitorMode ? '1' : '0');
    this.applyDocumentTheme();
    this.i18n.applyLocale(this.locale);
  }

  toPreferencesDto(): VisualPreferencesDto {
    return {
      theme: this.theme,
      locale: this.locale,
      overdriveUnlocked: this.overdriveUnlocked,
      pureMonitorMode: this.pureMonitorMode,
      minimizeToTray: this.minimizeToTray,
      launchAtLogin: this.launchAtLogin,
      autoReconnectOnWake: this.autoReconnectOnWake,
    };
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.initGeneration;
    this.teardown();
    this.transport = transport;
    try {
      const unsub = await transport.subscribePreferences((prefs) => {
        if (gen !== this.initGeneration) return;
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
    try {
      const synced = await this.transport.setVisualPreferences(this.toPreferencesDto());
      this.applyPreferences(synced);
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'PREFS', `setVisualPreferences failed: ${normalized.message}`);
    }
  }

  setTheme(next: StudioThemeId): void {
    this.theme = next;
    if (next === 'vdsf-overdrive') {
      this.overdriveUnlocked = true;
      writeStorage(STORAGE_KEYS.overdriveUnlocked, '1');
    }
    writeStorage(STORAGE_KEYS.theme, next);
    this.applyDocumentTheme();
    this.onNotice?.({ kind: 'theme_changed', theme: next });
    void this.persistPreferencesToHost();
  }

  cycleTheme(): void {
    const order: StudioThemeId[] = this.overdriveUnlocked
      ? ['starlight-monitor', 'sakura-sky', 'vdsf-overdrive']
      : ['starlight-monitor', 'sakura-sky'];
    const currentIndex = order.indexOf(this.theme);
    const next = order[(currentIndex + 1) % order.length];
    this.setTheme(next);
  }

  setLocale(next: StudioLocale): void {
    this.locale = next;
    writeStorage(STORAGE_KEYS.locale, next);
    this.i18n.applyLocale(next);
    this.onNotice?.({ kind: 'locale_changed', locale: next });
    void this.persistPreferencesToHost();
  }

  toggleLocale(): void {
    const next: StudioLocale = this.locale === 'zh-CN' ? 'en-US' : 'zh-CN';
    this.setLocale(next);
  }

  togglePureMonitorMode(): void {
    this.pureMonitorMode = !this.pureMonitorMode;
    writeStorage(STORAGE_KEYS.pureMonitorMode, this.pureMonitorMode ? '1' : '0');
    this.onNotice?.({ kind: 'pure_monitor_changed', enabled: this.pureMonitorMode });
    void this.persistPreferencesToHost();
  }

  async setMinimizeToTray(enabled: boolean): Promise<void> {
    this.minimizeToTray = enabled;
    if (!this.transport) return;
    try {
      const synced = await this.transport.setMinimizeToTray(enabled);
      this.applyPreferences(synced);
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs.push('WARN', 'TRAY_PREF', normalized.message);
    }
  }

  setLaunchAtLogin(enabled: boolean): void {
    this.launchAtLogin = enabled;
    void this.persistPreferencesToHost();
  }

  setCustomAssistantAvatar(dataUrl: string | null): boolean {
    this.avatarErrorCode = null;
    if (dataUrl !== null && !VALID_AVATAR_DATA_URL.test(dataUrl)) {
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
      this.setTheme('vdsf-overdrive');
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
      this.logs.push('INFO', 'EASTER_EGG', `Brand badge quote #${nextIndex + 1}`);
    }
  }

  dismissSecretQuote(): void {
    this.secretQuoteIndex = null;
  }

  dismissTemporalGreeting(): void {
    this.temporalGreetingDismissed = true;
  }
}
