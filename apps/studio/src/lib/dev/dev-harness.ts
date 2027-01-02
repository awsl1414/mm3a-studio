import { type I18nStore, isStudioLocale, type StudioLocale, type StudioWindowKind } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import type { OnboardingStore } from '../onboarding/store.svelte';
import type { OnboardingPersistedState } from '../onboarding/types';
import { type ExtendedPlatformCapabilities, parsePreviewPlatformQuery } from '../platform-registry';
import type { AutomationStore } from '../stores/automation.svelte';
import type { DeviceStore } from '../stores/device.svelte';
import type { EqWorkbenchStore } from '../stores/eq-workbench.svelte';
import type { GlassStore } from '../stores/glass.svelte';
import type { LogsStore } from '../stores/logs.svelte';
import type { MascotStore } from '../stores/mascot.svelte';
import type { OtaStore } from '../stores/ota.svelte';
import type { ThemeStore } from '../stores/theme.svelte';
import { isTauriRuntime, type StudioTransport } from '../transport';
import type {
  CommandError,
  LinuxUsbPermissionState,
  LinuxUsbPermissionStatusDto,
  NavSection,
  OtaStatusDto,
  StudioThemeId,
} from '../types';
import { redactValue } from './redact';
import {
  DEV_SCENARIOS,
  type DevScenarioId,
  type DevScenarioMeta,
  getDevScenarioMeta,
  HID_COLLISION_SCENARIO_ERROR,
  isDevScenarioId,
  isValidNavView,
  type MockOtaPhase,
  parseDevQuery,
} from './scenarios';
import {
  type TraceEntry,
  type TraceQueryOptions,
  TracingStudioTransport,
} from './tracing-transport';

const MAX_CAPTURED_ERRORS = 200;
const MAX_OVERFLOWING_ELEMENTS = 30;
const INSPECTED_CSS_VARS = [
  '--color-studio-bg',
  '--color-studio-surface',
  '--color-studio-panel',
  '--color-studio-elevated',
  '--color-studio-border',
  '--color-studio-ink',
  '--color-studio-muted',
  '--color-accent-cyan',
  '--color-accent-rose',
  '--color-accent-amber',
] as const;

export interface DevCapturedError {
  seq: number;
  kind: 'window_error' | 'unhandled_rejection' | 'console_error' | 'console_warn';
  timestamp: string;
  message: string;
  details?: unknown;
}

export interface DomOverflowElementInfo {
  tag: string;
  id: string | null;
  testId: string | null;
  className: string;
  rectRight: number;
  viewportWidth: number;
  scrollWidth: number;
  clientWidth: number;
}

export interface DomInspectionResult {
  viewport: {
    width: number;
    height: number;
  };
  scroll: {
    scrollWidth: number;
    clientWidth: number;
    scrollHeight: number;
    clientHeight: number;
    hasHorizontalOverflow: boolean;
    hasVerticalOverflow: boolean;
  };
  overflowingElements: DomOverflowElementInfo[];
  testIds: string[];
  cssVars: Record<string, string>;
  documentTitle: string;
  documentLang: string;
}

export interface StudioDevHarnessContext {
  windowKind: StudioWindowKind;
  transport: StudioTransport;
  deviceStore: DeviceStore;
  otaStore: OtaStore;
  themeStore: ThemeStore;
  logsStore: LogsStore;
  automationStore: AutomationStore;
  i18nStore: I18nStore;
  glassStore?: GlassStore;
  mascotStore?: MascotStore;
  eqWorkbenchStore?: EqWorkbenchStore;
  onboardingStore?: OnboardingStore;
  querySearch?: string;
}

export interface StudioDevHarnessApi {
  readonly version: '1.0.0';
  readonly windowKind: StudioWindowKind;
  readonly isTauri: boolean;
  readonly isPreview: boolean;
  ready(): Promise<void>;
  getState(): Record<string, unknown>;
  listScenarios(): DevScenarioMeta[];
  applyScenario(
    id: string,
  ): Promise<{ ok: boolean; scenario: string; revision: number; error?: string }>;
  navigate(section: string): { ok: boolean; activeSection: NavSection };
  setLocale(locale: 'zh-CN' | 'en-US'): { ok: boolean; locale: StudioLocale };
  setTheme(themeId: string): { ok: boolean; themeId: string; theme: StudioThemeId };
  setPlatform(platform: string | null): {
    ok: boolean;
    platform: ExtendedPlatformCapabilities;
  };
  getTrace(options?: TraceQueryOptions): TraceEntry[];
  clearTrace(): void;
  getErrors(): DevCapturedError[];
  clearErrors(): void;
  injectError(method: string, error: CommandError): void;
  clearInjectedErrors(): void;
  setLatency(ms: number): void;
  emitStaleSnapshot(): {
    ok: boolean;
    emittedRevision: number | null;
    currentRevision: number;
  };
  emitNavigate(tab: NavSection): { ok: boolean; activeSection: NavSection };
  setLinuxUsbPermission(
    status: Partial<LinuxUsbPermissionStatusDto> | LinuxUsbPermissionState,
  ): Promise<LinuxUsbPermissionStatusDto | null>;
  triggerOtaPhase(phase: MockOtaPhase): {
    ok: boolean;
    phase: MockOtaPhase;
    ota: OtaStatusDto;
    revision: number;
  };
  setOnboardingState?(
    patch: Partial<OnboardingPersistedState> & { openWelcome?: boolean },
  ): Promise<boolean>;
  inspectDom(): DomInspectionResult;
}

export interface StudioDevHarnessHandle {
  api: StudioDevHarnessApi;
  destroy(): void;
}

declare global {
  interface Window {
    __MM3A_DEV__?: StudioDevHarnessApi;
  }
}

function unwrapTransports(transport: StudioTransport): {
  tracing: TracingStudioTransport | null;
  mock: MockStudioTransport | null;
} {
  if (transport instanceof TracingStudioTransport) {
    const inner = transport.getInnerTransport();
    return {
      tracing: transport,
      mock: inner instanceof MockStudioTransport ? inner : null,
    };
  }
  return {
    tracing: null,
    mock: transport instanceof MockStudioTransport ? transport : null,
  };
}

function formatConsoleArgs(args: unknown[]): { message: string; details: unknown } {
  const redacted = redactValue(args);
  const parts = Array.isArray(redacted)
    ? redacted.map((item) => {
        if (typeof item === 'string') return item;
        try {
          return JSON.stringify(item);
        } catch {
          return String(item);
        }
      })
    : [String(redacted)];
  return {
    message: parts.join(' '),
    details: redacted,
  };
}

function inspectCurrentDom(): DomInspectionResult {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return {
      viewport: { width: 0, height: 0 },
      scroll: {
        scrollWidth: 0,
        clientWidth: 0,
        scrollHeight: 0,
        clientHeight: 0,
        hasHorizontalOverflow: false,
        hasVerticalOverflow: false,
      },
      overflowingElements: [],
      testIds: [],
      cssVars: {},
      documentTitle: '',
      documentLang: '',
    };
  }

  const root = document.documentElement;
  const viewportWidth = window.innerWidth || root.clientWidth || 0;
  const viewportHeight = window.innerHeight || root.clientHeight || 0;
  const scrollWidth = root.scrollWidth || 0;
  const clientWidth = root.clientWidth || viewportWidth;
  const scrollHeight = root.scrollHeight || 0;
  const clientHeight = root.clientHeight || viewportHeight;

  const computedRoot =
    typeof window.getComputedStyle === 'function' ? window.getComputedStyle(root) : null;
  const cssVars: Record<string, string> = {};
  for (const name of INSPECTED_CSS_VARS) {
    const inlineVal = root.style.getPropertyValue(name).trim();
    const computedVal = computedRoot ? computedRoot.getPropertyValue(name).trim() : '';
    cssVars[name] = computedVal || inlineVal;
  }

  const testIds: string[] = [];
  const testIdNodes = document.querySelectorAll('[data-testid]');
  for (const node of testIdNodes) {
    const id = node.getAttribute('data-testid');
    if (id) {
      testIds.push(id);
    }
  }

  const overflowingElements: DomOverflowElementInfo[] = [];
  if (viewportWidth > 0 && document.body) {
    const allElements = document.body.querySelectorAll('*');
    for (const el of allElements) {
      if (overflowingElements.length >= MAX_OVERFLOWING_ELEMENTS) {
        break;
      }
      const rect = el.getBoundingClientRect();
      const style =
        typeof window.getComputedStyle === 'function' ? window.getComputedStyle(el) : null;
      const overflowX = style?.overflowX ?? 'visible';
      const clipsHorizontal =
        overflowX === 'hidden' ||
        overflowX === 'auto' ||
        overflowX === 'scroll' ||
        overflowX === 'clip';
      const exceedsViewport = rect.width > 0 && rect.right > viewportWidth + 1;
      const exceedsOwnBox =
        !clipsHorizontal && el.clientWidth > 0 && el.scrollWidth > el.clientWidth + 1;

      if (exceedsViewport || exceedsOwnBox) {
        overflowingElements.push({
          tag: el.tagName.toLowerCase(),
          id: el.id || null,
          testId: el.getAttribute('data-testid'),
          className: typeof el.className === 'string' ? el.className.slice(0, 120) : '',
          rectRight: Math.round(rect.right * 100) / 100,
          viewportWidth,
          scrollWidth: el.scrollWidth,
          clientWidth: el.clientWidth,
        });
      }
    }
  }

  return {
    viewport: {
      width: viewportWidth,
      height: viewportHeight,
    },
    scroll: {
      scrollWidth,
      clientWidth,
      scrollHeight,
      clientHeight,
      hasHorizontalOverflow: clientWidth > 0 && scrollWidth > clientWidth + 1,
      hasVerticalOverflow: clientHeight > 0 && scrollHeight > clientHeight + 1,
    },
    overflowingElements,
    testIds,
    cssVars,
    documentTitle: document.title,
    documentLang: root.lang,
  };
}

/**
 * 安装开发态 Agent 运行时调试句柄 `window.__MM3A_DEV__`，仅限 `import.meta.env.DEV` 动态加载。
 * 返回句柄自带 `destroy()` 清理函数，卸载时恢复原生 `console`、移除事件监听并释放传输桥。
 */
export function installStudioDevHarness(context: StudioDevHarnessContext): StudioDevHarnessHandle {
  const {
    windowKind,
    transport,
    deviceStore,
    otaStore,
    themeStore,
    logsStore,
    automationStore,
    i18nStore,
    glassStore,
    mascotStore,
    eqWorkbenchStore,
  } = context;

  const { tracing, mock } = unwrapTransports(transport);
  tracing?.getBridgeClient().setWindowKind(windowKind);
  const tauri = isTauriRuntime();
  let currentScenario: DevScenarioId = 'v2-full';
  let capturedErrors: DevCapturedError[] = [];
  let errorSeq = 1;
  let destroyed = false;

  const recordCapturedError = (
    kind: DevCapturedError['kind'],
    message: string,
    details?: unknown,
  ): void => {
    if (destroyed) return;
    const entry: DevCapturedError = {
      seq: errorSeq++,
      kind,
      timestamp: new Date().toISOString(),
      message: String(redactValue(message)),
      ...(details !== undefined ? { details: redactValue(details) } : {}),
    };
    if (capturedErrors.length >= MAX_CAPTURED_ERRORS) {
      capturedErrors.shift();
    }
    capturedErrors.push(entry);
    tracing?.getBridgeClient().enqueue({
      kind: kind === 'console_warn' ? 'console' : 'error',
      timestamp: entry.timestamp,
      data: entry,
    });
  };

  const onWindowError = (event: ErrorEvent): void => {
    recordCapturedError('window_error', event.message || 'Uncaught window error', {
      filename: event.filename,
      lineno: event.lineno,
      colno: event.colno,
      error: event.error,
    });
  };

  const onUnhandledRejection = (event: PromiseRejectionEvent): void => {
    const reason = event.reason;
    const message =
      reason instanceof Error
        ? reason.message
        : typeof reason === 'string'
          ? reason
          : 'Unhandled promise rejection';
    recordCapturedError('unhandled_rejection', message, reason);
  };

  const originalConsoleError = console.error;
  const originalConsoleWarn = console.warn;

  if (typeof window !== 'undefined') {
    window.addEventListener('error', onWindowError);
    window.addEventListener('unhandledrejection', onUnhandledRejection);
  }

  console.error = (...args: unknown[]): void => {
    const formatted = formatConsoleArgs(args);
    recordCapturedError('console_error', formatted.message, formatted.details);
    originalConsoleError.apply(console, args);
  };

  console.warn = (...args: unknown[]): void => {
    const formatted = formatConsoleArgs(args);
    recordCapturedError('console_warn', formatted.message, formatted.details);
    originalConsoleWarn.apply(console, args);
  };

  const getState = (): Record<string, unknown> => {
    const raw = {
      windowKind,
      isTauri: tauri,
      isPreview: transport.isPreview,
      activeSection: deviceStore.activeSection,
      locale: i18nStore.locale,
      themeId: themeStore.activeThemeId,
      scenario: currentScenario,
      device: {
        loading: deviceStore.loading,
        isOnline: deviceStore.isOnline,
        isPreviewMode: deviceStore.isPreviewMode,
        activeSection: deviceStore.activeSection,
        snapshot: deviceStore.snapshot,
        lastError: deviceStore.lastError,
        hardwareError: deviceStore.hardwareError,
        lastActionNotice: deviceStore.lastActionNotice,
        linuxUsbPermission: deviceStore.linuxUsbPermission,
        linuxUsbAuthorizing: deviceStore.linuxUsbAuthorizing,
        communitySession: deviceStore.communitySession,
        communityPresetsCount: deviceStore.communityPresets.length,
        communityLoading: deviceStore.communityLoading,
        communityAuthError: deviceStore.communityAuthError,
        displayedVolume: deviceStore.displayedVolume,
        displayedBalanceDb: deviceStore.displayedBalanceDb,
        displayedLedBrightness: deviceStore.displayedLedBrightness,
        showStockFlashGuard: deviceStore.showStockFlashGuard,
        canControlMasterVolume: deviceStore.canControlMasterVolume,
        canControlOffTimer: deviceStore.canControlOffTimer,
        isPureBleConnection: deviceStore.isPureBleConnection,
        isV2LiteUacVolumeOnly: deviceStore.isV2LiteUacVolumeOnly,
        isDebugTrack: deviceStore.isDebugTrack,
        assistantMood: deviceStore.resolveAssistantMood(themeStore.theme),
      },
      ota: {
        selectedTarget: otaStore.selectedTarget,
        checklist: [...otaStore.checklist],
        checkedCount: otaStore.checkedCount,
        allChecked: otaStore.allChecked,
        fotValidated: otaStore.fotValidated,
        isOtaActive: otaStore.isOtaActive,
        isPostCommitHolding: otaStore.isPostCommitHolding,
        progressPercent: otaStore.progressPercent,
        holdRemainingSec: otaStore.holdRemainingSec,
        canStartFlash: otaStore.canStartFlash,
        otaProgress: otaStore.otaProgress,
        lastError: otaStore.lastError,
        statusNotice: otaStore.statusNotice,
      },
      logs: {
        count: logsStore.entries.length,
        entries: logsStore.entries.slice(0, 50),
      },
      theme: {
        theme: themeStore.theme,
        activeThemeId: themeStore.activeThemeId,
        locale: themeStore.locale,
        overdriveUnlocked: themeStore.overdriveUnlocked,
        pureMonitorMode: themeStore.pureMonitorMode,
        minimizeToTray: themeStore.minimizeToTray,
        launchAtLogin: themeStore.launchAtLogin,
        autoReconnectOnWake: themeStore.autoReconnectOnWake,
        popoverPinned: themeStore.popoverPinned,
        popoverAutoHideOnBlur: themeStore.popoverAutoHideOnBlur,
        communityDefaultRegion: themeStore.communityDefaultRegion,
        customThemesCount: themeStore.customThemes.length,
      },
      automation: {
        hotkeys: automationStore.hotkeys,
        sceneRules: automationStore.sceneRules,
        runtimeStatus: automationStore.runtimeStatus,
      },
      ...(glassStore
        ? {
            glass: {
              mode: glassStore.mode,
              intensity: glassStore.intensity,
              capabilities: glassStore.capabilities,
              nativeSyncError: glassStore.nativeSyncError,
            },
          }
        : {}),
      ...(mascotStore
        ? {
            mascot: {
              persona: mascotStore.persona,
              name: mascotStore.name,
              size: mascotStore.size,
              audioReactive: mascotStore.audioReactive,
              interactiveBubble: mascotStore.interactiveBubble,
              desktopPetOpen: mascotStore.desktopPetOpen,
              floatingOpacity: mascotStore.floatingOpacity,
              customizerOpen: mascotStore.customizerOpen,
              hasCustomAvatar: Boolean(mascotStore.customAvatar),
            },
          }
        : {}),
      ...(eqWorkbenchStore
        ? {
            eqWorkbench: {
              dirty: eqWorkbenchStore.dirty,
              bandCount: eqWorkbenchStore.bands.length,
              selectedBandIndex: eqWorkbenchStore.selectedBandIndex,
              preGainDb: eqWorkbenchStore.preGainDb,
              canUndo: eqWorkbenchStore.canUndo,
              canRedo: eqWorkbenchStore.canRedo,
              abActiveStashId: eqWorkbenchStore.abActiveStashId,
              selectedTargetId: eqWorkbenchStore.selectedTargetId,
              stashesCount: eqWorkbenchStore.stashes.length,
            },
          }
        : {}),
    };
    return redactValue(raw) as Record<string, unknown>;
  };

  const applyScenario = async (
    id: string,
  ): Promise<{ ok: boolean; scenario: string; revision: number; error?: string }> => {
    if (!isDevScenarioId(id)) {
      return {
        ok: false,
        scenario: id,
        revision: deviceStore.snapshot.revision,
        error: 'unknown_scenario',
      };
    }

    tracing?.clearInjectedErrors();
    deviceStore.clearError();
    deviceStore.clearCommunityAuthError();

    if (mock) {
      mock.applyDevScenario(id);
      await deviceStore.refreshLinuxUsbPermission();

      if (id === 'community-error') {
        await deviceStore.loadCommunityState();
      } else if (id === 'hid-collision') {
        deviceStore.lastError = structuredClone(HID_COLLISION_SCENARIO_ERROR);
      }

      currentScenario = id;
      tracing?.getBridgeClient().reportState(getState());
      return {
        ok: true,
        scenario: id,
        revision: deviceStore.snapshot.revision,
      };
    }

    const meta = getDevScenarioMeta(id);
    if (transport.setFirmwareTrackPreview && meta.connected) {
      await deviceStore.switchFirmwareTrackPreview(meta.track);
      currentScenario = id;
      tracing?.getBridgeClient().reportState(getState());
      return {
        ok: true,
        scenario: id,
        revision: deviceStore.snapshot.revision,
      };
    }

    return {
      ok: false,
      scenario: id,
      revision: deviceStore.snapshot.revision,
      error: 'mock_transport_required',
    };
  };

  const navigate = (section: string): { ok: boolean; activeSection: NavSection } => {
    if (!isValidNavView(section)) {
      return { ok: false, activeSection: deviceStore.activeSection };
    }
    deviceStore.activeSection = section;
    tracing?.getBridgeClient().reportState(getState());
    return { ok: true, activeSection: deviceStore.activeSection };
  };

  const setLocale = (locale: 'zh-CN' | 'en-US'): { ok: boolean; locale: StudioLocale } => {
    if (!isStudioLocale(locale)) {
      return { ok: false, locale: i18nStore.locale };
    }
    i18nStore.setLocale(locale);
    return { ok: true, locale: i18nStore.locale };
  };

  const setTheme = (themeId: string): { ok: boolean; themeId: string; theme: StudioThemeId } => {
    const ok = themeStore.selectTheme(themeId);
    return { ok, themeId: themeStore.activeThemeId, theme: themeStore.theme };
  };

  const setPlatform = (
    platform: string | null,
  ): { ok: boolean; platform: ExtendedPlatformCapabilities } => {
    if (platform === null || platform.trim() === '') {
      deviceStore.setPreviewPlatformOverride(null);
      return { ok: true, platform: deviceStore.extendedPlatform };
    }
    const resolved = parsePreviewPlatformQuery(`?mm3a_platform=${encodeURIComponent(platform)}`);
    if (!resolved) {
      return { ok: false, platform: deviceStore.extendedPlatform };
    }
    deviceStore.setPreviewPlatformOverride(resolved);
    tracing?.getBridgeClient().reportState(getState());
    return { ok: true, platform: deviceStore.extendedPlatform };
  };

  const setLatency = (ms: number): void => {
    if (tracing) {
      tracing.setLatency(ms);
    } else if (mock) {
      mock.setSimulatedLatencyMs(ms);
    }
  };

  const bootstrapPromise = (async (): Promise<void> => {
    const query = parseDevQuery(context.querySearch);
    if (query.scenario) {
      await applyScenario(query.scenario);
    }
    if (query.track) {
      if (mock) {
        await mock.setFirmwareTrackPreview(query.track);
      } else if (transport.setFirmwareTrackPreview) {
        await deviceStore.switchFirmwareTrackPreview(query.track);
      }
      if (!query.scenario) {
        const matched = DEV_SCENARIOS.find((item) => item.connected && item.track === query.track);
        if (matched) {
          currentScenario = matched.id;
        }
      }
    }
    if (query.locale) {
      setLocale(query.locale);
    }
    if (query.theme) {
      setTheme(query.theme);
    }
    if (query.platform) {
      setPlatform(query.platform);
    }
    if (query.view) {
      navigate(query.view);
    }
    if (query.latencyMs > 0) {
      setLatency(query.latencyMs);
    }
    tracing?.getBridgeClient().reportState(getState());
  })();

  const api: StudioDevHarnessApi = {
    version: '1.0.0',
    windowKind,
    isTauri: tauri,
    isPreview: transport.isPreview,

    ready(): Promise<void> {
      return bootstrapPromise;
    },

    getState,

    listScenarios(): DevScenarioMeta[] {
      return DEV_SCENARIOS.map((item) => ({ ...item }));
    },

    applyScenario,
    navigate,
    setLocale,
    setTheme,
    setPlatform,

    getTrace(options?: TraceQueryOptions): TraceEntry[] {
      return tracing ? tracing.getTrace(options) : [];
    },

    clearTrace(): void {
      tracing?.clearTrace();
    },

    getErrors(): DevCapturedError[] {
      return capturedErrors.map((entry) => structuredClone(entry));
    },

    clearErrors(): void {
      capturedErrors = [];
    },

    injectError(method: string, error: CommandError): void {
      if (tracing) {
        tracing.injectError(method, error);
      } else if (mock) {
        mock.injectNextError(method, error);
      }
    },

    clearInjectedErrors(): void {
      tracing?.clearInjectedErrors();
      mock?.clearInjectedErrors();
    },

    setLatency,

    emitStaleSnapshot() {
      if (!mock) {
        return {
          ok: false,
          emittedRevision: null,
          currentRevision: deviceStore.snapshot.revision,
        };
      }
      const stale = mock.emitStaleSnapshot();
      return {
        ok: true,
        emittedRevision: stale.revision,
        currentRevision: deviceStore.snapshot.revision,
      };
    },

    emitNavigate(tab: NavSection) {
      if (!isValidNavView(tab)) {
        return { ok: false, activeSection: deviceStore.activeSection };
      }
      if (mock) {
        mock.emitExternalNavigate(tab);
      } else {
        deviceStore.activeSection = tab;
      }
      return { ok: true, activeSection: deviceStore.activeSection };
    },

    async setLinuxUsbPermission(
      status: Partial<LinuxUsbPermissionStatusDto> | LinuxUsbPermissionState,
    ): Promise<LinuxUsbPermissionStatusDto | null> {
      if (!mock) {
        return deviceStore.linuxUsbPermission;
      }
      const patch: Partial<LinuxUsbPermissionStatusDto> =
        typeof status === 'string' ? { state: status } : status;
      mock.setMockLinuxUsbPermission(patch);
      return deviceStore.refreshLinuxUsbPermission();
    },

    triggerOtaPhase(phase: MockOtaPhase) {
      if (!mock) {
        return {
          ok: false,
          phase,
          ota: { ...otaStore.otaProgress },
          revision: deviceStore.snapshot.revision,
        };
      }
      mock.setMockOtaPhase(phase);
      return {
        ok: true,
        phase,
        ota: { ...otaStore.otaProgress },
        revision: deviceStore.snapshot.revision,
      };
    },

    async setOnboardingState(patch) {
      return context.onboardingStore ? context.onboardingStore.applyDevState(patch) : false;
    },

    inspectDom(): DomInspectionResult {
      return inspectCurrentDom();
    },
  };

  if (typeof window !== 'undefined') {
    window.__MM3A_DEV__ = api;
  }

  const destroy = (): void => {
    if (destroyed) return;
    destroyed = true;
    console.error = originalConsoleError;
    console.warn = originalConsoleWarn;
    if (typeof window !== 'undefined') {
      window.removeEventListener('error', onWindowError);
      window.removeEventListener('unhandledrejection', onUnhandledRejection);
      if (window.__MM3A_DEV__ === api) {
        delete window.__MM3A_DEV__;
      }
    }
    tracing?.dispose();
    if (!tracing) {
      mock?.dispose();
    }
  };

  return { api, destroy };
}
