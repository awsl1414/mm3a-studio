import { type Component, type ComponentProps, tick, untrack } from 'svelte';
import type { MobileBottomDockTab } from '../../components/mobile/MobileBottomDock.svelte';
import type { MobileTrackTone } from '../../components/mobile/MobileHeader.svelte';
import type MobileShellComponent from '../../components/mobile/MobileShell.svelte';
import type MobileStatusSheetComponent from '../../components/mobile/MobileStatusSheet.svelte';
import { MASCOT_SLOT_HEIGHTS } from '../constants';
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
  eqWorkbenchStore,
  i18nStore,
  logsStore,
  mascotStore,
  mountStudioStores,
  otaStore,
  themeStore,
  toastStore,
  unmountStudioStores,
} from '../stores';
import { glossaryStore } from '../stores/glossary.svelte';
import {
  buildNativeIosTabItems,
  type NativeIosUserInterfaceStyle,
  nativeIosTabBarStore,
} from '../stores/native-ios-tabbar.svelte';
import { isTauriRuntime, normalizeCommandError } from '../transport';
import type { NavSection, ThemeBaseScheme } from '../types';
import { rawPeakToNormalized } from '../vu-meter-math';

export type AndroidBackResult = 'consumed' | 'root';

export interface AndroidNativeBridge {
  setSystemBarScheme?: (scheme: ThemeBaseScheme) => void;
  requestSafeAreaInsets?: () => void;
}

declare global {
  interface Window {
    __mm3aHandleAndroidBack?: () => AndroidBackResult;
    __mm3aAndroidBridge?: AndroidNativeBridge;
  }
}

function dismissTopmostDomDialog(): boolean {
  if (typeof document === 'undefined') return false;
  const openDialogs = Array.from(document.querySelectorAll<HTMLElement>('[role="dialog"]')).filter(
    (el) =>
      el.getAttribute('data-state') !== 'closed' &&
      !el.hasAttribute('hidden') &&
      el.getAttribute('aria-hidden') !== 'true',
  );
  const topDialog = openDialogs.at(-1);
  if (!topDialog) return false;
  if (topDialog.getAttribute('data-close-disabled') === '1') {
    return true;
  }
  const closeTrigger = topDialog.querySelector<HTMLButtonElement>(
    '[data-dialog-close]:not(:disabled), [data-testid$="-close"]:not(:disabled)',
  );
  if (closeTrigger) {
    closeTrigger.click();
    return true;
  }
  topDialog.dispatchEvent(
    new KeyboardEvent('keydown', {
      key: 'Escape',
      code: 'Escape',
      bubbles: true,
      cancelable: true,
    }),
  );
  return true;
}

/**
 * 主窗口壳层控制器：集中编排桌面专属异步分包、Keep-Alive 面板挂载与回顶、
 * 窗口 Ready-to-Show 握手、全局快捷键及 iOS 原生底栏同步。
 */
export class AppShellController {
  // 非首屏核心视图全部按需动态分包，首帧仅同步解析 ConsoleView，亮窗后空闲静默预热其余页签
  LazyEqCommunityView = $state.raw<Component | null>(null);
  LazyLightSleepView = $state.raw<Component | null>(null);
  LazyFirmwareView = $state.raw<Component | null>(null);
  LazySettingsView = $state.raw<Component | null>(null);
  LazyMobileShell = $state.raw<Component<
    ComponentProps<typeof MobileShellComponent>,
    Record<string, never>,
    'mainEl'
  > | null>(null);
  LazyMobileStatusSheet = $state.raw<Component<
    ComponentProps<typeof MobileStatusSheetComponent>
  > | null>(null);

  // 桌面专属重模块与组件仅在非移动构建下动态按需加载，保证移动单入口零桌宠/零调试代码打入
  LazyAutomationView = $state.raw<Component | null>(null);
  LazyDebugView = $state.raw<Component | null>(null);
  LazyAcousticAssistantSlot = $state.raw<Component | null>(null);
  LazyAmbientEffectsCanvas = $state.raw<Component<{ vuLevel?: number }> | null>(null);
  LazyMascotCustomizerModal = $state.raw<Component | null>(null);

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
  private mobileShellPromise: Promise<void> | null = null;
  private readonly sectionChunkPromises = new Map<NavSection, Promise<void>>();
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
  isOtaNavLocked = $derived(otaStore.isOtaLocked);

  mobileTabs = $derived<readonly MobileBottomDockTab[]>(
    resolveMobileTabs({
      platform: this.resolvedPlatform,
      device: deviceStore.capabilities,
      connected: deviceStore.isOnline,
    }).map((tab) => ({
      id: tab.id,
      iconKey: tab.iconKey,
      label: i18nStore.m.common.mobileTabs[tab.id],
      showUpdateDot:
        tab.id === 'device_hub' &&
        deviceStore.snapshot.firmwareUpdate.updateAvailable &&
        !deviceStore.isPreviewMode &&
        !this.isOtaNavLocked,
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
  mobileTrackLabel = $derived.by(() => {
    if (deviceStore.isOnline) return this.mobileTrackCopy.shortLabel;
    if (deviceStore.isConnecting) {
      return deviceStore.connectionPhase === 'scanning'
        ? i18nStore.m.common.firmwareBadge.scanningLabel
        : i18nStore.m.common.firmwareBadge.connectingLabel;
    }
    return i18nStore.m.common.firmwareBadge.offlineLabel;
  });

  // 侧栏底部单行紧凑硬件链路微条（在线显真实采样率/蓝牙编码，连接中显正在连接，离线安静显示「待机中」）。
  connectionStatus = $derived.by(() => {
    const m = i18nStore.m;
    if (deviceStore.hardwareError) {
      return {
        label: m.common.connection.error,
        transport: m.common.connection.error,
        detail: '',
        dotClass: 'bg-accent-rose',
        textClass: 'text-accent-rose',
      };
    }
    if (deviceStore.isConnecting) {
      const text =
        deviceStore.connectionPhase === 'scanning'
          ? m.common.connection.scanning
          : m.common.connection.connecting;
      return {
        label: text,
        transport: text,
        detail: '',
        dotClass: 'bg-accent-cyan animate-pulse',
        textClass: 'text-studio-ink',
      };
    }
    if (deviceStore.snapshot.connected) {
      const snap = deviceStore.snapshot;
      const stream = snap.stream;
      const khz = (stream.sampleRateHz / 1_000).toFixed(1).replace(/\.0$/, '');
      const mode = snap.transportMode;
      const isBleOnly = mode === 'ble_gaia' || mode === 'ble_gatt';
      const isDualTransport = mode === 'usb_hid+ble_gaia' || mode === 'usb_and_ble';
      const isZh = i18nStore.locale === 'zh-CN';
      const compactDual = isZh ? 'USB+蓝牙' : 'USB+BLE';
      const transport = isBleOnly
        ? m.common.connection.transports.ble
        : isDualTransport
          ? compactDual
          : stream.transport;
      // 右侧音频流详情严格遵循真实音频输入源（inputSource），严禁在 BLE 控制链路下将 USB/AUX/光纤/同轴误标为蓝牙编解码。
      const detail = (() => {
        switch (snap.inputSource) {
          case 'Bluetooth':
            return deviceStore.telemetryCodecLabel ?? (stream.codecLabel || `${khz}kHz`);
          case 'Usb':
            return `${stream.bitDepth}-bit/${khz}kHz`;
          case 'Aux':
            return transport === 'AUX' ? `${stream.bitDepth}-bit/${khz}kHz` : `AUX · ${khz}kHz`;
          case 'Optical':
            return transport === 'OPT'
              ? `${stream.bitDepth}-bit/${khz}kHz`
              : `${isZh ? '光纤' : 'OPT'} · ${khz}kHz`;
          case 'Coax':
            return transport === 'COAX'
              ? `${stream.bitDepth}-bit/${khz}kHz`
              : `${isZh ? '同轴' : 'COAX'} · ${khz}kHz`;
        }
      })();
      const fullTransport = isBleOnly
        ? m.common.connection.transports.ble
        : isDualTransport
          ? m.common.connection.transports.usbAndBle
          : stream.transport;
      const inputLabel = m.common.inputs[snap.inputSource].label;
      const label =
        snap.inputSource === 'Bluetooth' && isBleOnly
          ? `${fullTransport} · ${detail}`
          : `${fullTransport} · ${inputLabel} · ${detail}`;
      return {
        label,
        transport,
        detail,
        dotClass: 'bg-accent-emerald',
        textClass: 'text-studio-ink',
      };
    }
    return {
      label: m.common.connection.standby,
      transport: m.common.connection.standby,
      detail: '',
      dotClass: 'bg-studio-subtle',
      textClass: 'text-studio-muted',
    };
  });

  ambientVuLevel = $derived.by(() => {
    const snap = deviceStore.snapshot;
    const vu = deviceStore.vuTelemetry;
    if (!snap.connected || snap.muted || snap.masterVolume === 0 || !vu) {
      return 0;
    }
    const raw = Math.max(vu.left_peak, vu.right_peak, vu.average_peak);
    return rawPeakToNormalized(raw);
  });

  ensureMobileShellLoaded(): Promise<void> {
    if (this.LazyMobileShell && this.LazyMobileStatusSheet) return Promise.resolve();
    if (!this.mobileShellPromise) {
      this.mobileShellPromise = Promise.all([
        this.LazyMobileShell
          ? Promise.resolve()
          : import('../../components/mobile/MobileShell.svelte').then((mod) => {
              this.LazyMobileShell = mod.default;
            }),
        this.LazyMobileStatusSheet
          ? Promise.resolve()
          : import('../../components/mobile/MobileStatusSheet.svelte').then((mod) => {
              this.LazyMobileStatusSheet = mod.default;
            }),
      ])
        .then(() => undefined)
        .catch((err) => {
          this.mobileShellPromise = null;
          const normalized = normalizeCommandError(err);
          logsStore.push('WARN', 'MOBILE_LAZY', `${normalized.code}: ${normalized.message}`);
        });
    }
    return this.mobileShellPromise;
  }

  ensureSectionLoaded(section: NavSection): Promise<void> {
    if (section === 'console') return Promise.resolve();
    const existing = this.sectionChunkPromises.get(section);
    if (existing) return existing;

    let task: Promise<void> | null = null;
    if (section === 'eq_community' && !this.LazyEqCommunityView) {
      task = import('../../components/EqCommunityView.svelte').then((mod) => {
        this.LazyEqCommunityView = mod.default;
      });
    } else if (section === 'light_sleep' && !this.LazyLightSleepView) {
      task = import('../../components/LightSleepView.svelte').then((mod) => {
        this.LazyLightSleepView = mod.default;
      });
    } else if (section === 'firmware' && !this.LazyFirmwareView) {
      task = import('../../components/FirmwareView.svelte').then((mod) => {
        this.LazyFirmwareView = mod.default;
      });
    } else if (section === 'settings' && !this.LazySettingsView) {
      task = import('../../components/SettingsView.svelte').then((mod) => {
        this.LazySettingsView = mod.default;
      });
    } else if (section === 'automation' && !__MM3A_MOBILE_BUILD__ && !this.LazyAutomationView) {
      task = import('../../components/AutomationView.svelte').then((mod) => {
        this.LazyAutomationView = mod.default;
      });
    } else if (section === 'debug' && !__MM3A_MOBILE_BUILD__ && !this.LazyDebugView) {
      task = import('../../components/DebugView.svelte').then((mod) => {
        this.LazyDebugView = mod.default;
      });
    }

    if (!task) return Promise.resolve();
    const tracked = task.catch((err) => {
      this.sectionChunkPromises.delete(section);
      const normalized = normalizeCommandError(err);
      logsStore.push('WARN', 'VIEW_LAZY', `${section}: ${normalized.code}: ${normalized.message}`);
    });
    this.sectionChunkPromises.set(section, tracked);
    return tracked;
  }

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
    if (this.desktopChunksPromise) return;
    // 移动端优先静默预拉取高频分包（EQ 社区与设置页），跳过桌面专属模块避免首屏后带宽与解析争抢。
    const tasks: Promise<unknown>[] = [
      this.ensureSectionLoaded('eq_community'),
      this.ensureSectionLoaded('settings'),
      this.ensureSectionLoaded('light_sleep'),
      this.ensureSectionLoaded('firmware'),
    ];
    if (!__MM3A_MOBILE_BUILD__ && !this.isMobileShell) {
      tasks.push(
        this.ensureAssistantSlotLoaded(),
        desktopSettingsChunks.preload(),
        import('../../components/AmbientEffectsCanvas.svelte').then((mod) => {
          this.LazyAmbientEffectsCanvas = mod.default;
        }),
        import('../../components/mascot/MascotCustomizerModal.svelte').then((mod) => {
          this.LazyMascotCustomizerModal = mod.default;
        }),
        this.ensureSectionLoaded('automation'),
        this.ensureSectionLoaded('debug'),
      );
    }
    this.desktopChunksPromise = Promise.all(tasks)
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
    if (
      !__MM3A_MOBILE_BUILD__ &&
      !this.isMobileShell &&
      this.resolvedPlatform.supportsDesktopMascot
    ) {
      void this.ensureAssistantSlotLoaded();
    }
    if (this.desktopChunksPromise) return;
    if (this.idlePreloadHandle !== null || this.idlePreloadTimer !== null) return;
    if (typeof requestIdleCallback === 'function') {
      this.idlePreloadHandle = requestIdleCallback(
        () => {
          this.idlePreloadHandle = null;
          this.preloadDesktopExclusiveChunks();
        },
        { timeout: 600 },
      );
    } else {
      this.idlePreloadTimer = setTimeout(() => {
        this.idlePreloadTimer = null;
        this.preloadDesktopExclusiveChunks();
      }, 0);
    }
  }

  /** 启动主窗口全量生命周期（在 `App.svelte` 的 `onMount` 中调用并返回卸载清理函数）。 */
  mount(): () => void {
    // 侧栏助手容器已预留精确高度（零 CLS），仅并行预热而绝不阻塞首帧 Ready-to-Show。
    if (!__MM3A_MOBILE_BUILD__ && this.resolvedPlatform.supportsDesktopMascot) {
      void this.ensureAssistantSlotLoaded();
    }
    const mobileShellReady = this.isMobileShell
      ? this.ensureMobileShellLoaded()
      : Promise.resolve();

    let disposed = false;
    let nativeIosTabBarMounted = false;
    let readyRafId: number | null = null;
    let readyFallbackTimer: ReturnType<typeof setTimeout> | null = null;
    let compactNavMql: MediaQueryList | null = null;
    const unsubContextReset = deviceStore.subscribeDeviceContextReset((reason) => {
      eqWorkbenchStore.clearDeviceTransientState(reason);
    });
    const androidBackHandler = () => this.handleAndroidBack();
    if (typeof window !== 'undefined') {
      window.__mm3aHandleAndroidBack = androidBackHandler;
      window.__mm3aAndroidBridge?.requestSafeAreaInsets?.();
    }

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
        // 主窗首帧就绪后再在空闲期静默预热其余非首屏视图与桌面专属重块，零首屏 I/O 与编译争抢。
        this.mainWindowReadyDispatched = true;
        this.scheduleDesktopBackgroundPreload();
      };

      if (typeof requestAnimationFrame === 'function') {
        readyRafId = requestAnimationFrame(() => {
          readyRafId = null;
          flushReady();
        });
        // 隐藏态 WKWebView 会节流 rAF；完成 Svelte `tick()` 同步 DOM flush 后 16 ms（1 帧）兜底即可即时亮窗。
        readyFallbackTimer = setTimeout(flushReady, 16);
      } else {
        flushReady();
      }
    };

    void (async () => {
      try {
        await Promise.all([mountStudioStores('main'), mobileShellReady]);
        if (!disposed && this.isMobileShell && !this.LazyMobileShell) {
          await this.ensureMobileShellLoaded();
        }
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
      if (typeof window !== 'undefined' && window.__mm3aHandleAndroidBack === androidBackHandler) {
        delete window.__mm3aHandleAndroidBack;
      }
      unsubContextReset();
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
    if (typeof document === 'undefined') return;
    const { dataset } = document.documentElement;
    const nextOs = this.resolvedPlatform.os;
    const nextFormFactor = this.resolvedPlatform.formFactor;
    const nextOverlay = this.isMacDesktopTauri ? '1' : '0';
    if (dataset.os !== nextOs) {
      dataset.os = nextOs;
    }
    if (dataset.formFactor !== nextFormFactor) {
      dataset.formFactor = nextFormFactor;
    }
    if (dataset.macosOverlay !== nextOverlay) {
      dataset.macosOverlay = nextOverlay;
    }
  }

  syncActiveSectionState(section: NavSection): void {
    untrack(() => {
      if (!this.mountedSections[section]) {
        this.mountedSections[section] = true;
      }
      if (section !== 'console') {
        void this.ensureSectionLoaded(section);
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

  syncAndroidSystemBars(scheme: ThemeBaseScheme): void {
    if (typeof window === 'undefined') return;
    window.__mm3aAndroidBridge?.setSystemBarScheme?.(scheme);
  }

  handleDocumentVisibilityChange = (): void => {
    if (typeof document === 'undefined' || document.visibilityState !== 'visible') return;
    this.syncAndroidSystemBars(themeStore.resolvedScheme);
    if (typeof window !== 'undefined') {
      window.__mm3aAndroidBridge?.requestSafeAreaInsets?.();
    }
  };

  /**
   * Android 系统返回手势分层优先级栈：
   * 1. 关闭最顶层可关闭弹窗 / 抽屉（术语百科 → 状态详情 Sheet → 通用 `[role="dialog"]`），即使在 OTA 期间亦允许收起只读浮层；
   * 2. OTA 锁定态消费剩余返回手势并弹出锁定提示，禁止切换页面或退出；
   * 3. 移动端「设备」分页下由 `firmware` 回退至 `light_sleep`；
   * 4. 移动端非 `console` 页签回退至 `console`；
   * 5. 位于 `console` 根节点且无浮层时返回 `'root'`，交由原生侧 `moveTaskToBack(true)`。
   */
  handleAndroidBack(): AndroidBackResult {
    if (glossaryStore.open) {
      glossaryStore.close();
      return 'consumed';
    }
    if (this.mobileStatusSheetOpen) {
      this.mobileStatusSheetOpen = false;
      return 'consumed';
    }
    if (dismissTopmostDomDialog()) {
      return 'consumed';
    }
    if (this.isOtaNavLocked) {
      this.handleMobileLockedTabAttempt();
      return 'consumed';
    }
    if (
      this.activeMobileTab === 'device_hub' &&
      (this.mobileDeviceHubSubpage === 'firmware' || deviceStore.activeSection === 'firmware')
    ) {
      this.handleDeviceHubSubpageChange('light_sleep');
      return 'consumed';
    }
    if (this.activeMobileTab !== 'console') {
      this.handleMobileTabChange('console');
      return 'consumed';
    }
    return 'root';
  }

  handleMainKeydown = (event: KeyboardEvent): void => {
    if (!this.isMobileShell && this.resolvedPlatform.supportsGlobalShortcuts) {
      if (automationStore.handleWindowKeydown(event, { isOtaLocked: this.isOtaNavLocked })) {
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
