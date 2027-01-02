import { readBootHint, writeBootHint } from '../../boot-hint';
import {
  BUILTIN_THEME_PALETTES,
  createDefaultAppUpdatePreferences,
  createDefaultNotificationPreferences,
  DEFAULT_APPEARANCE_MODE,
  DEFAULT_THEME_ID,
} from '../../constants';
import { deriveAssistantMood, resolveTemporalGreetingId, STUDIO_THEMES } from '../../easter-eggs';
import {
  DEFAULT_LOCALE,
  i18nStore as defaultI18nStore,
  type I18nStore,
  type Messages,
  type StudioLocale,
  type StudioWindowKind,
} from '../../i18n';
import type { StudioTransport } from '../../transport';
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
  isCustomThemeTokens,
  type NavSection,
  type NotificationCategoryPreferencesDto,
  type NotificationDispatchResultDto,
  type NotificationPreferencesDto,
  type StudioSnapshotDto,
  type StudioThemeId,
  type TemporalGreetingId,
  type ThemeBaseScheme,
  type VisualPreferencesDto,
} from '../../types';
import { LatestRequestGate } from '../../utils/latest-request-gate';
import type { LogsStore } from '../logs.svelte';
import { updateCustomAssistantAvatar } from './avatar';
import {
  createCustomThemeOp,
  deleteCustomThemeOp,
  exportCustomThemeOp,
  importCustomThemeOp,
  persistCommunityRegionEntry,
  persistCustomThemesEntry,
  updateCustomThemeOp,
} from './custom-themes';
import { ThemeEasterEggController } from './easter-eggs';
import { dispatchTemporalGreeting } from './greeting';
import {
  type CustomThemeMutationResult,
  cloneNotificationPrefs,
  detectSystemColorScheme,
  isValidThemeId,
  serializePreferencesSignature,
} from './helpers';
import { getPreferencesRevision, ThemePrefsWriter } from './prefs-writer';
import { reloadThemeStorage, resolveBootHintState, type ThemeStoreOptions } from './storage';
import { applyNormalizedPreferences, buildPreferencesDto, subscribeThemeTransport } from './sync';
import {
  attachMediaSchemeListener,
  queryHostSystemColorScheme,
  syncThemeToDocument,
} from './system-scheme';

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
  popoverPinned = $state(false);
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
  private unsubs: Array<() => void> = [];
  private removeSystemSchemeListener: (() => void) | null = null;
  private initGeneration = 0;
  private systemSchemeSyncSeq = 0;
  private hostSystemSchemeAuthoritative = false;
  private lastAppliedPrefsSignature: string | null = null;
  private lastAppliedDomSignature: string | null = null;
  private lastBootHintSignature: string | null = null;
  private hasInlineCustomCssVars = false;
  private lastAuthoritativePrefs: VisualPreferencesDto | null = null;
  preferencesRevision = 0;
  private receivedLivePreferencesBroadcast = false;
  private readonly prefsWriter: ThemePrefsWriter;
  private readonly communityRegionGate = new LatestRequestGate();
  private readonly customThemesGate = new LatestRequestGate();
  private readonly avatarGate = new LatestRequestGate();
  private readonly easterEggs: ThemeEasterEggController;
  private readonly logs: LogsStore;
  private readonly i18n: I18nStore;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly onError?: (err: CommandError) => void;
  private readonly onThemeApplied?: (immediate?: boolean, source?: 'local' | 'remote') => void;
  private readonly onGlassPreferencesSynced?: (
    mode: GlassSurfaceMode,
    intensity: GlassIntensity,
  ) => void;
  private readonly useHostSystemColorScheme: () => boolean;

  themeMeta = $derived(STUDIO_THEMES[this.theme]);
  resolvedScheme = $derived<ThemeBaseScheme>(
    this.appearanceMode === 'system' ? this.systemScheme : this.appearanceMode,
  );
  activeCustomTheme = $derived(
    this.customThemes.find((item) => item.id === this.activeThemeId) ?? null,
  );

  constructor(options: ThemeStoreOptions) {
    this.logs = options.logs;
    this.i18n = options.i18n ?? defaultI18nStore;
    this.useHostSystemColorScheme =
      options.useHostSystemColorScheme ??
      (() => !(typeof __MM3A_MOBILE_BUILD__ !== 'undefined' && __MM3A_MOBILE_BUILD__));
    this.onNotice = options.onNotice;
    this.onError = options.onError;
    this.onThemeApplied = options.onThemeApplied;
    this.onGlassPreferencesSynced = options.onGlassPreferencesSynced;
    this.prefsWriter = new ThemePrefsWriter({
      getTransport: () => this.transport,
      logs: this.logs,
      onSynced: (prefs, source) => {
        this.lastAppliedPrefsSignature = null;
        this.applyPreferences(prefs, { source });
      },
      onRollback: (prefs) => {
        this.lastAppliedPrefsSignature = null;
        this.applyPreferences(prefs, { source: 'rollback' });
      },
      onClearError: () => {
        this.lastError = null;
      },
      onError: (err) => {
        this.lastError = err;
        this.onError?.(err);
      },
    });
    this.easterEggs = new ThemeEasterEggController({
      logs: this.logs,
      onKonamiUnlocked: () => {
        this.overdriveUnlocked = true;
        this.selectTheme('vdsf-overdrive');
        options.onKonamiUnlocked?.();
      },
      onSecretKeyword: options.onSecretKeyword,
      onSecretQuote: (nextIndex) => {
        this.secretQuoteIndex = nextIndex;
        options.onSecretQuote?.(nextIndex);
      },
    });
  }

  deriveMood(activeSection: NavSection, snapshot: StudioSnapshotDto): AssistantMood {
    return deriveAssistantMood({ theme: this.theme, activeSection, snapshot });
  }

  getActivePalette(): { scheme: ThemeBaseScheme; tokens: CustomThemeTokens } {
    const scheme = this.resolvedScheme;
    if (this.activeCustomTheme) {
      return { scheme, tokens: { ...this.activeCustomTheme.variants[scheme] } };
    }
    return { scheme, tokens: { ...BUILTIN_THEME_PALETTES[this.theme][scheme] } };
  }

  applyDocumentTheme(source: 'local' | 'remote' = 'local'): void {
    const res = syncThemeToDocument({
      theme: this.theme,
      resolvedScheme: this.resolvedScheme,
      customSource:
        this.previewOverride ??
        (this.activeCustomTheme
          ? {
              scheme: this.resolvedScheme,
              tokens: this.activeCustomTheme.variants[this.resolvedScheme],
            }
          : null),
      lastAppliedDomSignature: this.lastAppliedDomSignature,
      hasInlineCustomCssVars: this.hasInlineCustomCssVars,
    });
    this.lastAppliedDomSignature = res.lastAppliedDomSignature;
    this.hasInlineCustomCssVars = res.hasInlineCustomCssVars;
    if (res.changed) this.onThemeApplied?.(undefined, source);
  }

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
    if (!this.lastAuthoritativePrefs) this.lastAuthoritativePrefs = this.toPreferencesDto();
    this.lastAppliedPrefsSignature = null;
  }

  private writeLocalPreferencesCache(): void {
    const nextSig = `${this.theme}|${this.appearanceMode}|${this.locale}|${this.glassMode}|${this.glassIntensity}`;
    if (nextSig === this.lastBootHintSignature) return;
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
    persistCustomThemesEntry(this.transport, this.customThemes, this.logs);
  }

  private applySystemSchemeUpdate(
    scheme: ThemeBaseScheme,
    persistHost = false,
    immediateGlass = false,
  ): void {
    this.systemScheme = scheme;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    if (immediateGlass) this.onThemeApplied?.(true);
    if (persistHost) void this.persistPreferencesToHost();
  }

  private canUseHostSystemColorScheme(transport: StudioTransport | null = this.transport): boolean {
    return Boolean(transport?.getSystemColorScheme && this.useHostSystemColorScheme());
  }

  async syncSystemColorSchemeFromHost(
    options: { persistHost?: boolean; immediateGlass?: boolean } = {},
  ): Promise<ThemeBaseScheme> {
    const persistHost = options.persistHost ?? false;
    const immediateGlass = options.immediateGlass ?? false;
    const transport = this.transport;
    const seq = ++this.systemSchemeSyncSeq;
    return queryHostSystemColorScheme({
      canUseHost: this.canUseHostSystemColorScheme(transport),
      getSystemColorScheme: transport?.getSystemColorScheme?.bind(transport),
      logs: this.logs,
      isCurrent: () => seq === this.systemSchemeSyncSeq,
      getCurrent: () => this.systemScheme,
      onAuthoritative: (scheme) => {
        this.hostSystemSchemeAuthoritative = true;
        this.systemScheme = scheme;
        if (this.appearanceMode === 'system')
          this.applySystemSchemeUpdate(scheme, persistHost, immediateGlass);
      },
      onFallback: (fallback) => {
        if (this.appearanceMode === 'system')
          this.applySystemSchemeUpdate(fallback, persistHost, immediateGlass);
        else this.systemScheme = fallback;
      },
    });
  }

  attachSystemSchemeListener(): void {
    if (this.removeSystemSchemeListener) return;
    this.removeSystemSchemeListener = attachMediaSchemeListener(() => {
      if (this.appearanceMode !== 'system') return;
      if (this.canUseHostSystemColorScheme()) {
        void this.syncSystemColorSchemeFromHost({ persistHost: false, immediateGlass: true });
        return;
      }
      this.applySystemSchemeUpdate(detectSystemColorScheme(), false, true);
    });
  }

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
    const boot = resolveBootHintState();
    this.appearanceMode = boot.appearanceMode;
    this.systemScheme = boot.systemScheme;
    this.theme = boot.theme;
    this.activeThemeId = boot.theme;
    if (boot.overdriveUnlocked) this.overdriveUnlocked = true;
    if (boot.locale) this.locale = boot.locale;
    if (boot.glassMode) this.glassMode = boot.glassMode;
    if (boot.glassIntensity) this.glassIntensity = boot.glassIntensity;
    this.attachSystemSchemeListener();
    this.applyDocumentTheme();
    this.i18n.applyLocale(this.locale, windowKind);
  }

  applyPreferences(
    prefs: VisualPreferencesDto,
    options?: { source?: 'live' | 'snapshot' | 'local' | 'rollback' },
  ): void {
    const source = options?.source ?? 'local';
    const incomingRev = getPreferencesRevision(prefs);
    if (source === 'live') {
      this.receivedLivePreferencesBroadcast = true;
    }
    if (incomingRev > 0 && this.preferencesRevision > 0 && incomingRev < this.preferencesRevision) {
      return;
    }
    if (
      source === 'snapshot' &&
      this.receivedLivePreferencesBroadcast &&
      incomingRev <= this.preferencesRevision
    ) {
      return;
    }
    const incomingSig = serializePreferencesSignature(prefs);
    if (
      incomingSig === this.lastAppliedPrefsSignature &&
      this.lastAppliedDomSignature !== null &&
      incomingRev <= this.preferencesRevision
    ) {
      return;
    }
    const { localeChanged, glassChanged, shouldSyncHostSystemScheme } = applyNormalizedPreferences(
      this,
      prefs,
      this.hostSystemSchemeAuthoritative,
    );
    if (incomingRev > this.preferencesRevision) {
      this.preferencesRevision = incomingRev;
    }
    if (shouldSyncHostSystemScheme && this.canUseHostSystemColorScheme()) {
      void this.syncSystemColorSchemeFromHost({ persistHost: false, immediateGlass: true });
    }
    this.lastAuthoritativePrefs = this.toPreferencesDto();
    this.lastAppliedPrefsSignature = incomingSig;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme(source === 'live' || source === 'snapshot' ? 'remote' : 'local');
    if (localeChanged || this.i18n.locale !== this.locale) this.i18n.applyLocale(this.locale);
    if (glassChanged) this.onGlassPreferencesSynced?.(this.glassMode, this.glassIntensity);
  }

  toPreferencesDto(): VisualPreferencesDto {
    return buildPreferencesDto(this);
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
    await reloadThemeStorage({
      transport: this.transport,
      scope,
      logs: this.logs,
      communityRegionGate: this.communityRegionGate,
      customThemesGate: this.customThemesGate,
      avatarGate: this.avatarGate,
      getCustomThemes: () => this.customThemes,
      setCommunityRegion: (region) => {
        this.communityDefaultRegion = region;
      },
      setCustomThemes: (themes) => {
        this.customThemes = themes;
        this.applyDocumentTheme();
      },
      setAssistantAvatar: (dataUrl) => {
        this.customAssistantAvatar = dataUrl;
      },
    });
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.initGeneration;
    this.teardown();
    this.transport = transport;
    this.receivedLivePreferencesBroadcast = false;
    const activeUnsubs = await subscribeThemeTransport({
      transport,
      logs: this.logs,
      isCurrent: () => gen === this.initGeneration,
      onPreferences: (prefs, sig) => {
        this.receivedLivePreferencesBroadcast = true;
        if (this.prefsWriter.handleIncomingBroadcast(prefs, sig)) {
          this.applyPreferences(prefs, { source: 'live' });
        }
      },
      onSystemTheme: (scheme) => {
        if (this.appearanceMode !== 'system') return;
        this.hostSystemSchemeAuthoritative = true;
        this.applySystemSchemeUpdate(scheme, false, true);
      },
      onStorageReload: (scope) => {
        void this.reloadFromStorage(scope);
      },
    });
    if (gen !== this.initGeneration) {
      for (const fn of activeUnsubs) fn();
      return;
    }
    this.unsubs = activeUnsubs;
    const tasks: Promise<unknown>[] = [this.reloadFromStorage('all')];
    if (this.canUseHostSystemColorScheme(transport)) {
      tasks.push(this.syncSystemColorSchemeFromHost({ persistHost: false, immediateGlass: false }));
    }
    await Promise.all(tasks);
  }

  destroy(): void {
    this.initGeneration += 1;
    this.systemSchemeSyncSeq += 1;
    this.communityRegionGate.invalidate();
    this.customThemesGate.invalidate();
    this.avatarGate.invalidate();
    this.hostSystemSchemeAuthoritative = false;
    this.previewOverride = null;
    this.preferencesRevision = 0;
    this.receivedLivePreferencesBroadcast = false;
    this.prefsWriter.reset();
    this.easterEggs.reset();
    this.removeSystemSchemeListener?.();
    this.removeSystemSchemeListener = null;
    this.teardown();
  }

  private teardown(): void {
    for (const fn of this.unsubs) fn();
    this.unsubs = [];
  }

  async persistPreferencesToHost(): Promise<void> {
    const payload = this.toPreferencesDto();
    await this.prefsWriter.run(
      'PREFS',
      serializePreferencesSignature(payload),
      this.lastAuthoritativePrefs,
      () => this.lastAuthoritativePrefs,
      (t) => t.setVisualPreferences(payload),
    );
  }

  selectTheme(id: string): boolean {
    this.captureAuthoritativeBaselineIfNeeded();
    this.previewOverride = null;
    if (isValidThemeId(id)) {
      this.theme = id;
      this.activeThemeId = id;
      if (id === 'vdsf-overdrive') this.overdriveUnlocked = true;
    } else {
      const found = this.customThemes.find((item) => item.id === id);
      if (!found) return false;
      this.activeThemeId = found.id;
    }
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
    this.selectTheme(order[(order.indexOf(this.theme) + 1) % order.length]);
  }

  private commitCustomThemeMutation(
    nextThemes: CustomThemeDefinition[],
    notice: ActionNotice,
    nextActiveId?: string,
  ): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.previewOverride = null;
    this.customThemes = nextThemes;
    if (nextActiveId !== undefined) this.activeThemeId = nextActiveId;
    this.writeLocalPreferencesCache();
    this.applyDocumentTheme();
    this.onNotice?.(notice);
    this.persistCustomThemesToStorage();
    void this.persistPreferencesToHost();
  }

  private readonly customThemeOpsHost = {
    getCustomThemes: () => this.customThemes,
    getActiveThemeId: () => this.activeThemeId,
    getBaseTheme: () => this.theme,
    commit: (nextThemes: CustomThemeDefinition[], notice: ActionNotice, nextActiveId?: string) =>
      this.commitCustomThemeMutation(nextThemes, notice, nextActiveId),
    onNotice: (notice: ActionNotice) => this.onNotice?.(notice),
  };

  createCustomTheme(input: {
    name: string;
    variants: CustomThemeVariants;
  }): CustomThemeMutationResult {
    return createCustomThemeOp(this.customThemeOpsHost, input);
  }
  updateCustomTheme(def: CustomThemeDefinition): CustomThemeMutationResult {
    return updateCustomThemeOp(this.customThemeOpsHost, def);
  }
  deleteCustomTheme(id: string): boolean {
    return deleteCustomThemeOp(this.customThemeOpsHost, id);
  }
  exportCustomThemeJson(id: string): string | null {
    return exportCustomThemeOp(this.customThemeOpsHost, id);
  }
  importCustomThemeJson(rawJson: string): CustomThemeMutationResult {
    return importCustomThemeOp(this.customThemeOpsHost, rawJson);
  }

  setLocale(next: StudioLocale): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.locale = next;
    this.writeLocalPreferencesCache();
    this.i18n.applyLocale(next);
    void this.persistPreferencesToHost();
  }

  toggleLocale(): void {
    this.setLocale(this.locale === 'zh-CN' ? 'en-US' : 'zh-CN');
  }

  togglePureMonitorMode(): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.pureMonitorMode = !this.pureMonitorMode;
    void this.persistPreferencesToHost();
  }

  setPureMonitorMode(enabled: boolean): void {
    if (this.pureMonitorMode !== enabled) this.togglePureMonitorMode();
  }

  async setMinimizeToTray(enabled: boolean): Promise<void> {
    this.captureAuthoritativeBaselineIfNeeded();
    const fallback = this.lastAuthoritativePrefs ?? {
      ...this.toPreferencesDto(),
      minimizeToTray: this.minimizeToTray,
    };
    this.minimizeToTray = enabled;
    await this.prefsWriter.run(
      'TRAY_PREF',
      serializePreferencesSignature(this.toPreferencesDto()),
      fallback,
      () => this.lastAuthoritativePrefs,
      (t) => t.setMinimizeToTray(enabled),
    );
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
    persistCommunityRegionEntry(this.transport, region, this.logs);
  }

  setAutoReconnectOnWake(enabled: boolean): void {
    this.captureAuthoritativeBaselineIfNeeded();
    this.autoReconnectOnWake = enabled;
    void this.persistPreferencesToHost();
  }

  setAmbientEffect(effect: AmbientVisualEffect): void {
    if (!isAmbientVisualEffect(effect) || this.ambientEffect === effect) return;
    this.captureAuthoritativeBaselineIfNeeded();
    this.ambientEffect = effect;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  setAmbientEffectIntensity(intensity: AmbientEffectIntensity): void {
    if (!isAmbientEffectIntensity(intensity) || this.ambientEffectIntensity === intensity) return;
    this.captureAuthoritativeBaselineIfNeeded();
    this.ambientEffectIntensity = intensity;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  setFestiveEasterEggsEnabled(enabled: boolean): void {
    if (this.festiveEasterEggsEnabled === enabled) return;
    this.captureAuthoritativeBaselineIfNeeded();
    this.festiveEasterEggsEnabled = enabled;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  setNotificationsEnabled(enabled: boolean): void {
    if (this.notifications.enabled === enabled) return;
    this.captureAuthoritativeBaselineIfNeeded();
    this.notifications = { ...cloneNotificationPrefs(this.notifications), enabled };
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  setNotificationCategory(
    category: keyof NotificationCategoryPreferencesDto,
    enabled: boolean,
  ): void {
    if (this.notifications.categories[category] === enabled) return;
    this.captureAuthoritativeBaselineIfNeeded();
    const next = cloneNotificationPrefs(this.notifications);
    next.categories[category] = enabled;
    this.notifications = next;
    this.writeLocalPreferencesCache();
    void this.persistPreferencesToHost();
  }

  async maybeDispatchTemporalGreeting(
    transport: StudioTransport,
    messages: Messages = this.i18n.m,
    now: Date = new Date(),
  ): Promise<NotificationDispatchResultDto | null> {
    const { greetingId, result } = await dispatchTemporalGreeting({
      transport,
      messages,
      notifications: this.notifications,
      logs: this.logs,
      now,
      onMarkShown: (dedupeKey) => {
        const next = cloneNotificationPrefs(this.notifications);
        next.lastGreetingNoticeKey = dedupeKey;
        this.notifications = next;
        this.writeLocalPreferencesCache();
      },
    });
    this.temporalGreetingId = greetingId;
    return result;
  }

  setCustomAssistantAvatar(dataUrl: string | null): boolean {
    return updateCustomAssistantAvatar({
      dataUrl,
      transport: this.transport,
      logs: this.logs,
      setAvatar: (v) => {
        this.customAssistantAvatar = v;
      },
      setErrorCode: (code) => {
        this.avatarErrorCode = code;
      },
      onUpdated: (custom) => this.onNotice?.({ kind: 'avatar_updated', custom }),
    });
  }

  setAvatarErrorCode(code: AvatarErrorCode | null): void {
    this.avatarErrorCode = code;
  }

  handleGlobalKeydown = (event: KeyboardEvent): void => {
    this.easterEggs.handleKeydown(event);
  };

  tapBrandBadge(): void {
    this.easterEggs.tapBrandBadge();
  }

  dismissSecretQuote(): void {
    this.secretQuoteIndex = null;
  }
}
