import { type Component, tick, untrack } from 'svelte';
import type { MobileBottomDockTab } from '../../components/mobile/MobileBottomDock.svelte';
import type { MobileTrackTone } from '../../components/mobile/MobileHeader.svelte';
import { MASCOT_SLOT_HEIGHTS, VU_METER_CONFIG } from '../constants';
import { desktopSettingsChunks } from '../desktop-chunks.svelte';
import {
  type MobileDeviceHubSubpage,
  type MobileTabId,
  mapMobileTabToNavSection,
  mapNavSectionToMobileTab,
  resolveDesktopNav,
  resolveMobileTabs,
} from '../platform-registry';
import {
  automationStore,
  deviceStore,
  i18nStore,
  logsStore,
  mascotStore,
  mountStudioStores,
  otaStore,
  themeStore,
  toastStore,
  unmountStudioStores,
} from '../stores';
import {
  buildNativeIosTabItems,
  type NativeIosUserInterfaceStyle,
  nativeIosTabBarStore,
} from '../stores/native-ios-tabbar.svelte';
import { isTauriRuntime, normalizeCommandError } from '../transport';
import type { NavSection } from '../types';

function isEditableKeyboardTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (target.isContentEditable) return true;
  return Boolean(target.closest('[contenteditable="true"], [role="textbox"]'));
}

/**
 * 主窗口壳层控制器：集中编排桌面专属异步分包、Keep-Alive 面板挂载与回顶、
 * 窗口 Ready-to-Show 握手、全局快捷键、DevLab 开关及 iOS 原生底栏同步。
 */
export class AppShellController {
  // 桌面专属重模块与组件仅在非移动构建下动态按需加载，保证移动单入口零桌宠/零调试代码打入
  LazyAutomationView = $state.raw<Component | null>(null);
  LazyDebugView = $state.raw<Component | null>(null);
  LazyAcousticAssistantSlot = $state.raw<Component | null>(null);
  LazyAmbientEffectsCanvas = $state.raw<Component<{ vuLevel?: number }> | null>(null);
  LazyMascotCustomizerModal = $state.raw<Component | null>(null);

  // 开发态或显式 dev bundle 下的开发面板动态挂载槽（默认生产构建 0 字节树摇）
  devDrawerComponent = $state.raw<Component<{ open?: boolean; onClose?: () => void }> | null>(null);
  devDrawerOpen = $state(false);
  private devDrawerLoading = false;

  mobileDeviceHubSubpage = $state<MobileDeviceHubSubpage>('light_sleep');
  mobileStatusSheetOpen = $state(false);
  mainWindowReadyDispatched = $state(false);
  mainScrollEl = $state<HTMLElement | null>(null);
  mobileScrollEl = $state<HTMLElement | null>(null);
  isCompactDesktopNav = $state(
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(max-width: 767px)').matches
      : false,
  );
  mountedSections = $state<Record<NavSection, boolean>>({
    console: true,
    eq_community: false,
    light_sleep: false,
    firmware: false,
    automation: false,
    settings: false,
    debug: false,
  });

  private lastActiveSection: NavSection = 'console';
  private desktopChunksPromise: Promise<void> | null = null;
  private assistantSlotPromise: Promise<void> | null = null;
  private idlePreloadHandle: number | null = null;
  private idlePreloadTimer: ReturnType<typeof setTimeout> | null = null;

  resolvedPlatform = $derived(deviceStore.extendedPlatform);
  isMobileShell = $derived(__MM3A_MOBILE_BUILD__ || this.resolvedPlatform.formFactor === 'mobile');
  isMacDesktopTauri = $derived(
    !this.isMobileShell && isTauriRuntime() && this.resolvedPlatform.os === 'macos',
  );
  assistantSlotHeightPx = $derived(
    themeStore.pureMonitorMode
      ? MASCOT_SLOT_HEIGHTS.collapsed
      : MASCOT_SLOT_HEIGHTS[mascotStore.size],
  );

  visibleNavItems = $derived(
    resolveDesktopNav({
      platform: this.resolvedPlatform,
      device: deviceStore.capabilities,
      connected: deviceStore.isOnline,
    }).map((entry) => ({
      id: entry.id,
      ...i18nStore.m.common.nav[entry.id],
    })),
  );

  currentNav = $derived(
    this.visibleNavItems.find((item) => item.id === deviceStore.activeSection) ??
      this.visibleNavItems[0],
  );

  activeMobileTab = $derived<MobileTabId>(mapNavSectionToMobileTab(deviceStore.activeSection));
  isOtaNavLocked = $derived(otaStore.isOtaActive || otaStore.isPostCommitHolding);

  mobileTabs = $derived<readonly MobileBottomDockTab[]>(
    resolveMobileTabs({
      platform: this.resolvedPlatform,
      device: deviceStore.capabilities,
      connected: deviceStore.isOnline,
    }).map((tab) => ({
      id: tab.id,
      iconKey: tab.iconKey,
      label: i18nStore.m.common.mobileTabs[tab.id],
    })),
  );

  mobileHeaderTitle = $derived.by(() => {
    if (this.activeMobileTab === 'device_hub') {
      return i18nStore.m.common.nav[this.mobileDeviceHubSubpage].label;
    }
    return this.currentNav.label;
  });

  mobileTrackCopy = $derived(i18nStore.m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack]);
  mobileTrackTone = $derived<MobileTrackTone>(
    !deviceStore.isOnline ? 'offline' : deviceStore.showStockFlashGuard ? 'stock' : 'custom',
  );
  mobileTrackLabel = $derived(
    deviceStore.isOnline
      ? this.mobileTrackCopy.shortLabel
      : i18nStore.m.common.firmwareBadge.offlineLabel,
  );

  // 侧栏底部单行紧凑硬件链路微条（在线显真实采样率/蓝牙编码，离线安静显示「待机中」避免多处重复「未连接」）。
  connectionStatus = $derived.by(() => {
    const m = i18nStore.m;
    if (deviceStore.hardwareError) {
      return {
        label: m.common.connection.error,
        dotClass: 'bg-accent-rose',
        textClass: 'text-accent-rose',
      };
    }
    if (deviceStore.snapshot.connected) {
      const stream = deviceStore.snapshot.stream;
      const khz = (stream.sampleRateHz / 1_000).toFixed(1).replace(/\.0$/, '');
      const summary =
        deviceStore.snapshot.transportMode === 'ble_gatt'
          ? `${m.common.connection.transports.ble} · ${deviceStore.telemetryCodecLabel ?? stream.codecLabel}`
          : `${stream.transport} · ${stream.bitDepth}-bit/${khz}kHz`;
      return {
        label: summary,
        dotClass: 'bg-accent-emerald',
        textClass: 'text-studio-ink',
      };
    }
    return {
      label: m.common.connection.standby,
      dotClass: 'bg-studio-subtle',
      textClass: 'text-studio-muted',
    };
  });

  ambientVuLevel = $derived.by(() => {
    const snap = deviceStore.snapshot;
    if (!snap.connected || snap.muted || snap.masterVolume === 0 || !snap.vu) {
      return 0;
    }
    const raw = Math.max(snap.vu.left_peak, snap.vu.right_peak, snap.vu.average_peak);
    return Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
  });

  ensureAssistantSlotLoaded(): Promise<void> {
    if (__MM3A_MOBILE_BUILD__) return Promise.resolve();
    if (this.LazyAcousticAssistantSlot) return Promise.resolve();
    if (!this.assistantSlotPromise) {
      this.assistantSlotPromise = import('../../components/AcousticAssistantSlot.svelte')
        .then((mod) => {
          this.LazyAcousticAssistantSlot = mod.default;
        })
        .catch((err) => {
          this.assistantSlotPromise = null;
          const normalized = normalizeCommandError(err);
          logsStore.push('WARN', 'DESKTOP_LAZY', `${normalized.code}: ${normalized.message}`);
        });
    }
    return this.assistantSlotPromise;
  }

  preloadDesktopExclusiveChunks(): void {
    if (__MM3A_MOBILE_BUILD__ || this.desktopChunksPromise) return;
    this.desktopChunksPromise = Promise.all([
      this.ensureAssistantSlotLoaded(),
      desktopSettingsChunks.preload(),
      import('../../components/AmbientEffectsCanvas.svelte').then((mod) => {
        this.LazyAmbientEffectsCanvas = mod.default;
      }),
      import('../../components/mascot/MascotCustomizerModal.svelte').then((mod) => {
        this.LazyMascotCustomizerModal = mod.default;
      }),
      import('../../components/AutomationView.svelte').then((mod) => {
        this.LazyAutomationView = mod.default;
      }),
      import('../../components/DebugView.svelte').then((mod) => {
        this.LazyDebugView = mod.default;
      }),
    ])
      .then(() => undefined)
      .catch((err) => {
        this.desktopChunksPromise = null;
        const normalized = normalizeCommandError(err);
        logsStore.push('WARN', 'DESKTOP_LAZY', `${normalized.code}: ${normalized.message}`);
      });
  }

  private cancelIdleDesktopPreload(): void {
    if (this.idlePreloadHandle !== null && typeof cancelIdleCallback === 'function') {
      cancelIdleCallback(this.idlePreloadHandle);
      this.idlePreloadHandle = null;
    }
    if (this.idlePreloadTimer !== null) {
      clearTimeout(this.idlePreloadTimer);
      this.idlePreloadTimer = null;
    }
  }

  scheduleDesktopBackgroundPreload(): void {
    if (__MM3A_MOBILE_BUILD__ || this.desktopChunksPromise) return;
    if (this.idlePreloadHandle !== null || this.idlePreloadTimer !== null) return;
    if (typeof requestIdleCallback === 'function') {
      this.idlePreloadHandle = requestIdleCallback(() => {
        this.idlePreloadHandle = null;
        this.preloadDesktopExclusiveChunks();
      });
    } else {
      this.idlePreloadTimer = setTimeout(() => {
        this.idlePreloadTimer = null;
        this.preloadDesktopExclusiveChunks();
      }, 0);
    }
  }

  toggleDevDrawer(): void {
    if (!(import.meta.env.DEV || __MM3A_DEV_BUNDLE__)) return;
    if (this.devDrawerOpen) {
      this.devDrawerOpen = false;
      return;
    }
    this.devDrawerOpen = true;
    if (this.devDrawerComponent || this.devDrawerLoading) return;
    this.devDrawerLoading = true;
    void import('../../components/dev/DevLabDrawer.svelte')
      .then((mod) => {
        this.devDrawerComponent = mod.default;
      })
      .catch((err) => {
        const normalized = normalizeCommandError(err);
        logsStore.push('WARN', 'DEV_LAB', `${normalized.code}: ${normalized.message}`);
        this.devDrawerOpen = false;
      })
      .finally(() => {
        this.devDrawerLoading = false;
      });
  }

  /** 启动主窗口全量生命周期（在 `App.svelte` 的 `onMount` 中调用并返回卸载清理函数）。 */
  mount(): () => void {
    // 进入 onMount 第一行立即并发启动侧栏助手模块加载，避免与主状态水合串行等待。
    const assistantReady =
      !__MM3A_MOBILE_BUILD__ && this.resolvedPlatform.supportsDesktopMascot
        ? this.ensureAssistantSlotLoaded()
        : Promise.resolve();

    let disposed = false;
    let nativeIosTabBarMounted = false;
    let readyRafId: number | null = null;
    let readyFallbackTimer: ReturnType<typeof setTimeout> | null = null;
    let compactNavMql: MediaQueryList | null = null;

    const handleCompactNavChange = (event: MediaQueryListEvent) => {
      this.isCompactDesktopNav = event.matches;
    };
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      compactNavMql = window.matchMedia('(max-width: 767px)');
      this.isCompactDesktopNav = compactNavMql.matches;
      compactNavMql.addEventListener('change', handleCompactNavChange);
    }

    const scheduleMainWindowReady = () => {
      let sent = false;
      const flushReady = () => {
        if (sent || disposed) return;
        sent = true;
        if (readyRafId !== null && typeof cancelAnimationFrame === 'function') {
          cancelAnimationFrame(readyRafId);
          readyRafId = null;
        }
        if (readyFallbackTimer !== null) {
          clearTimeout(readyFallbackTimer);
          readyFallbackTimer = null;
        }
        void deviceStore.notifyMainWindowReady();
        // 主窗首帧就绪后再在空闲期静默预热其余桌面专属重块，不与首帧抢占 I/O 与编译预算。
        this.mainWindowReadyDispatched = true;
        if (!__MM3A_MOBILE_BUILD__ && this.resolvedPlatform.formFactor === 'desktop') {
          this.scheduleDesktopBackgroundPreload();
        }
      };

      if (typeof requestAnimationFrame === 'function') {
        readyRafId = requestAnimationFrame(() => {
          readyRafId = null;
          flushReady();
        });
        // 若隐藏态 WKWebView 节流 rAF，短兜底定时器保证完成首帧 DOM flush 后及时展现主窗。
        readyFallbackTimer = setTimeout(flushReady, 50);
      } else {
        flushReady();
      }
    };

    void (async () => {
      try {
        await Promise.all([mountStudioStores('main'), assistantReady]);
        await tick();
        if (
          !disposed &&
          (__MM3A_MOBILE_BUILD__ || deviceStore.extendedPlatform.formFactor === 'mobile')
        ) {
          nativeIosTabBarMounted = true;
          await nativeIosTabBarStore.init(
            {
              onTabSelected: (tab) => this.handleMobileTabChange(tab),
              onLockedAttempt: () => this.handleMobileLockedTabAttempt(),
            },
            { platformOs: deviceStore.extendedPlatform.os },
          );
        }
      } finally {
        if (!disposed) {
          scheduleMainWindowReady();
        }
      }
    })();

    return () => {
      disposed = true;
      compactNavMql?.removeEventListener('change', handleCompactNavChange);
      this.cancelIdleDesktopPreload();
      if (readyRafId !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(readyRafId);
      }
      if (readyFallbackTimer !== null) {
        clearTimeout(readyFallbackTimer);
      }
      if (nativeIosTabBarMounted) {
        nativeIosTabBarStore.destroy();
      }
      unmountStudioStores();
    };
  }

  syncDocumentDataset(): void {
    if (typeof document !== 'undefined') {
      document.documentElement.dataset.os = this.resolvedPlatform.os;
      document.documentElement.dataset.formFactor = this.resolvedPlatform.formFactor;
      document.documentElement.dataset.macosOverlay = this.isMacDesktopTauri ? '1' : '0';
    }
  }

  syncActiveSectionState(section: NavSection): void {
    untrack(() => {
      if (!this.mountedSections[section]) {
        this.mountedSections[section] = true;
      }
      if (section !== this.lastActiveSection) {
        this.lastActiveSection = section;
        if (this.mainScrollEl && this.mainScrollEl.scrollTop !== 0) {
          this.mainScrollEl.scrollTop = 0;
        }
        if (this.mobileScrollEl && this.mobileScrollEl.scrollTop !== 0) {
          this.mobileScrollEl.scrollTop = 0;
        }
      }
    });
    if (section === 'light_sleep' || section === 'firmware') {
      this.mobileDeviceHubSubpage = section;
    } else if (this.isMobileShell && (section === 'automation' || section === 'debug')) {
      deviceStore.activeSection = 'console';
    }
  }

  syncNativeIosTabBar(): void {
    if (!this.isMobileShell || !nativeIosTabBarStore.available) return;
    const customLabels: Partial<Record<MobileTabId, string>> = {};
    for (const tab of this.mobileTabs) {
      customLabels[tab.id] = tab.label;
    }
    const items = buildNativeIosTabItems(i18nStore.locale, customLabels);
    const palette = themeStore.getActivePalette();
    const userInterfaceStyle: NativeIosUserInterfaceStyle =
      themeStore.appearanceMode === 'system' ? 'unspecified' : palette.scheme;
    void nativeIosTabBarStore.syncState({
      items,
      activeTab: this.activeMobileTab,
      userInterfaceStyle,
      tintHex: palette.tokens.accentCyan,
      locked: this.isOtaNavLocked,
    });
  }

  handleMainKeydown = (event: KeyboardEvent): void => {
    if (
      (import.meta.env.DEV || __MM3A_DEV_BUNDLE__) &&
      (event.metaKey || event.ctrlKey) &&
      event.shiftKey &&
      !event.altKey &&
      event.key.toLowerCase() === 'd' &&
      !isEditableKeyboardTarget(event.target)
    ) {
      event.preventDefault();
      this.toggleDevDrawer();
      return;
    }

    if (!this.isMobileShell && this.resolvedPlatform.supportsGlobalShortcuts) {
      if (automationStore.handleWindowKeydown(event)) {
        return;
      }
    }
    // 统一跳过输入框，触发 Konami 超频烟花解锁与 snow/xmas/gift/sakura 秘密口令。
    themeStore.handleGlobalKeydown(event);
  };

  handleMobileTabChange = (nextTab: MobileTabId): void => {
    if (this.isOtaNavLocked) {
      this.handleMobileLockedTabAttempt();
      return;
    }
    deviceStore.activeSection = mapMobileTabToNavSection(nextTab, this.mobileDeviceHubSubpage);
  };

  handleMobileLockedTabAttempt = (): void => {
    toastStore.pushNotice({ kind: 'ota_navigation_locked' });
  };

  handleDeviceHubSubpageChange = (nextSubpage: MobileDeviceHubSubpage): void => {
    if (this.isOtaNavLocked) return;
    this.mobileDeviceHubSubpage = nextSubpage;
    deviceStore.activeSection = nextSubpage;
  };
}
