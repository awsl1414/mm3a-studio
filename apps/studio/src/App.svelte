<script lang="ts">
import {
  Cpu,
  Eye,
  EyeOff,
  Keyboard,
  Lightbulb,
  Radio,
  Settings,
  Sliders,
  Terminal,
  Wifi,
  WifiOff,
} from '@lucide/svelte';
import { type Component, onMount, tick } from 'svelte';
import BrandMark from './components/BrandMark.svelte';
import ConsoleView from './components/ConsoleView.svelte';
import EqCommunityView from './components/EqCommunityView.svelte';
import FirmwareBadge from './components/FirmwareBadge.svelte';
import FirmwareView from './components/FirmwareView.svelte';
import LightSleepView from './components/LightSleepView.svelte';
import LiquidGlassDefs from './components/LiquidGlassDefs.svelte';
import type { MobileBottomDockTab } from './components/mobile/MobileBottomDock.svelte';
import type { MobileTrackTone } from './components/mobile/MobileHeader.svelte';
import MobileShell from './components/mobile/MobileShell.svelte';
import SettingsView from './components/SettingsView.svelte';
import { LiquidGlassSegment, ToastStack } from './components/ui';
import MobileBottomSheet from './components/ui/MobileBottomSheet.svelte';
import { FIRMWARE_TRACKS, MASCOT_SLOT_HEIGHTS, VU_METER_CONFIG } from './lib/constants';
import { attachGlassPointerSpecular } from './lib/glass-pointer';
import {
  type MobileDeviceHubSubpage,
  type MobileTabId,
  mapMobileTabToNavSection,
  mapNavSectionToMobileTab,
  resolveDesktopNav,
  resolveMobileTabs,
} from './lib/platform-registry';
import {
  automationStore,
  deviceStore,
  i18nStore,
  logsStore,
  mascotStore,
  mountStudioStores,
  otaStore,
  themeStore,
  unmountStudioStores,
} from './lib/stores';
import { isTauriRuntime, normalizeCommandError } from './lib/transport';

const DEVICE_HUB_SUBPAGES: ReadonlyArray<{ id: MobileDeviceHubSubpage }> = [
  { id: 'light_sleep' },
  { id: 'firmware' },
];
const PREVIEW_TRACK_ITEMS = FIRMWARE_TRACKS.map((track) => ({ id: track }));

// 桌面专属重模块与组件仅在非移动构建下动态按需加载，保证移动单入口零桌宠/零调试代码打入
let LazyAutomationView = $state.raw<Component | null>(null);
let LazyDebugView = $state.raw<Component | null>(null);
let LazyAcousticAssistantSlot = $state.raw<Component | null>(null);
let LazyAmbientEffectsCanvas = $state.raw<Component<{ vuLevel?: number }> | null>(null);
let LazyMascotCustomizerModal = $state.raw<Component | null>(null);

// 非生产环境 DevLab 动态挂载槽（由 import.meta.env.DEV 门控，生产构建 0 字节树摇）
let LazyDevLabDrawer = $state.raw<Component<{ open?: boolean; onClose?: () => void }> | null>(null);
let devLabOpen = $state(false);
let devLabLoading = $state(false);

let mobileDeviceHubSubpage = $state<MobileDeviceHubSubpage>('light_sleep');
let mobileStatusSheetOpen = $state(false);
let mainWindowReadyDispatched = $state(false);

let desktopChunksPromise: Promise<void> | null = null;
let assistantSlotPromise: Promise<void> | null = null;
let idlePreloadHandle: number | null = null;
let idlePreloadTimer: ReturnType<typeof setTimeout> | null = null;

function ensureAssistantSlotLoaded(): Promise<void> {
  if (__MM3A_MOBILE_BUILD__) return Promise.resolve();
  if (LazyAcousticAssistantSlot) return Promise.resolve();
  if (!assistantSlotPromise) {
    assistantSlotPromise = import('./components/AcousticAssistantSlot.svelte')
      .then((mod) => {
        LazyAcousticAssistantSlot = mod.default;
      })
      .catch((err) => {
        assistantSlotPromise = null;
        const normalized = normalizeCommandError(err);
        logsStore.push('WARN', 'DESKTOP_LAZY', `${normalized.code}: ${normalized.message}`);
      });
  }
  return assistantSlotPromise;
}

function preloadDesktopExclusiveChunks(): void {
  if (__MM3A_MOBILE_BUILD__ || desktopChunksPromise) return;
  desktopChunksPromise = Promise.all([
    ensureAssistantSlotLoaded(),
    import('./components/AmbientEffectsCanvas.svelte').then((mod) => {
      LazyAmbientEffectsCanvas = mod.default;
    }),
    import('./components/mascot/MascotCustomizerModal.svelte').then((mod) => {
      LazyMascotCustomizerModal = mod.default;
    }),
    import('./components/AutomationView.svelte').then((mod) => {
      LazyAutomationView = mod.default;
    }),
    import('./components/DebugView.svelte').then((mod) => {
      LazyDebugView = mod.default;
    }),
  ])
    .then(() => undefined)
    .catch((err) => {
      desktopChunksPromise = null;
      const normalized = normalizeCommandError(err);
      logsStore.push('WARN', 'DESKTOP_LAZY', `${normalized.code}: ${normalized.message}`);
    });
}

function cancelIdleDesktopPreload(): void {
  if (idlePreloadHandle !== null && typeof cancelIdleCallback === 'function') {
    cancelIdleCallback(idlePreloadHandle);
    idlePreloadHandle = null;
  }
  if (idlePreloadTimer !== null) {
    clearTimeout(idlePreloadTimer);
    idlePreloadTimer = null;
  }
}

function scheduleDesktopBackgroundPreload(): void {
  if (__MM3A_MOBILE_BUILD__ || desktopChunksPromise) return;
  if (idlePreloadHandle !== null || idlePreloadTimer !== null) return;
  if (typeof requestIdleCallback === 'function') {
    idlePreloadHandle = requestIdleCallback(() => {
      idlePreloadHandle = null;
      preloadDesktopExclusiveChunks();
    });
  } else {
    idlePreloadTimer = setTimeout(() => {
      idlePreloadTimer = null;
      preloadDesktopExclusiveChunks();
    }, 0);
  }
}

function toggleDevLabDrawer(): void {
  if (!import.meta.env.DEV) return;
  if (devLabOpen) {
    devLabOpen = false;
    return;
  }
  devLabOpen = true;
  if (LazyDevLabDrawer || devLabLoading) return;
  devLabLoading = true;
  void import('./components/dev/DevLabDrawer.svelte')
    .then((mod) => {
      LazyDevLabDrawer = mod.default;
    })
    .catch((err) => {
      const normalized = normalizeCommandError(err);
      logsStore.push('WARN', 'DEV_LAB', `${normalized.code}: ${normalized.message}`);
      devLabOpen = false;
    })
    .finally(() => {
      devLabLoading = false;
    });
}

let resolvedPlatform = $derived(deviceStore.extendedPlatform);
let isMobileShell = $derived(__MM3A_MOBILE_BUILD__ || resolvedPlatform.formFactor === 'mobile');
let isMacDesktopTauri = $derived(
  !isMobileShell && isTauriRuntime() && resolvedPlatform.os === 'macos',
);
let assistantSlotHeightPx = $derived(
  themeStore.pureMonitorMode
    ? MASCOT_SLOT_HEIGHTS.collapsed
    : MASCOT_SLOT_HEIGHTS[mascotStore.size],
);

onMount(() => {
  // 进入 onMount 第一行立即并发启动侧栏助手模块加载，避免与主状态水合串行等待。
  const assistantReady =
    !__MM3A_MOBILE_BUILD__ && resolvedPlatform.supportsDesktopMascot
      ? ensureAssistantSlotLoaded()
      : Promise.resolve();

  let disposed = false;
  let readyRafId: number | null = null;
  let readyFallbackTimer: ReturnType<typeof setTimeout> | null = null;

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
      const transport = deviceStore.getTransport();
      if (transport?.notifyMainWindowReady) {
        void transport.notifyMainWindowReady().catch((err) => {
          const normalized = normalizeCommandError(err);
          logsStore.push('WARN', 'WINDOW', `${normalized.code}: ${normalized.message}`);
        });
      }
      // 主窗首帧就绪后再在空闲期静默预热其余桌面专属重块，不与首帧抢占 I/O 与编译预算。
      mainWindowReadyDispatched = true;
      if (!__MM3A_MOBILE_BUILD__ && resolvedPlatform.formFactor === 'desktop') {
        scheduleDesktopBackgroundPreload();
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
    } finally {
      if (!disposed) {
        scheduleMainWindowReady();
      }
    }
  })();

  return () => {
    disposed = true;
    cancelIdleDesktopPreload();
    if (readyRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(readyRafId);
    }
    if (readyFallbackTimer !== null) {
      clearTimeout(readyFallbackTimer);
    }
    unmountStudioStores();
  };
});

$effect(() => {
  if (__MM3A_MOBILE_BUILD__ || isMobileShell) return;
  if (
    deviceStore.activeSection === 'automation' ||
    deviceStore.activeSection === 'debug' ||
    mascotStore.customizerOpen
  ) {
    preloadDesktopExclusiveChunks();
  }
});

$effect(() => {
  if (mainWindowReadyDispatched && !__MM3A_MOBILE_BUILD__ && !isMobileShell) {
    scheduleDesktopBackgroundPreload();
  }
});

$effect(() => {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.os = resolvedPlatform.os;
    document.documentElement.dataset.formFactor = resolvedPlatform.formFactor;
    document.documentElement.dataset.macosOverlay = isMacDesktopTauri ? '1' : '0';
  }
});

$effect(() => {
  const section = deviceStore.activeSection;
  if (section === 'light_sleep' || section === 'firmware') {
    mobileDeviceHubSubpage = section;
  } else if (isMobileShell && (section === 'automation' || section === 'debug')) {
    deviceStore.activeSection = 'console';
  }
});

let m = $derived(i18nStore.m);

let visibleNavItems = $derived(
  resolveDesktopNav({
    platform: resolvedPlatform,
    device: deviceStore.capabilities,
    connected: deviceStore.isOnline,
  }).map((entry) => ({
    id: entry.id,
    ...m.common.nav[entry.id],
  })),
);

let currentNav = $derived(
  visibleNavItems.find((item) => item.id === deviceStore.activeSection) ?? visibleNavItems[0],
);

let activeMobileTab = $derived<MobileTabId>(mapNavSectionToMobileTab(deviceStore.activeSection));
let isOtaNavLocked = $derived(otaStore.isOtaActive || otaStore.isPostCommitHolding);

let mobileTabs = $derived<readonly MobileBottomDockTab[]>(
  resolveMobileTabs({
    platform: resolvedPlatform,
    device: deviceStore.capabilities,
    connected: deviceStore.isOnline,
  }).map((tab) => ({
    id: tab.id,
    iconKey: tab.iconKey,
    label:
      tab.id === 'device_hub'
        ? i18nStore.locale === 'en-US'
          ? 'Device'
          : '灯光固件'
        : m.common.nav[tab.defaultSection].mobileLabel,
  })),
);

let mobileHeaderTitle = $derived.by(() => {
  if (activeMobileTab === 'device_hub') {
    return m.common.nav[mobileDeviceHubSubpage].label;
  }
  return currentNav.label;
});

let mobileTrackCopy = $derived(m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack]);
let mobileTrackTone = $derived<MobileTrackTone>(
  !deviceStore.isOnline ? 'offline' : deviceStore.showStockFlashGuard ? 'stock' : 'custom',
);
let mobileTrackLabel = $derived(
  deviceStore.isOnline ? mobileTrackCopy.shortLabel : m.common.firmwareBadge.offlineLabel,
);

// 硬件状态指示卡仅反映真实硬件/传输状态，绝不被社区 HTTP 报错污染。
let connectionStatus = $derived(
  deviceStore.hardwareError
    ? {
        label: m.common.connection.error,
        dotClass: 'bg-accent-rose',
        textClass: 'text-accent-rose',
      }
    : deviceStore.snapshot.connected
      ? {
          label: deviceStore.snapshot.deviceName,
          dotClass: 'bg-accent-emerald',
          textClass: 'text-accent-emerald',
        }
      : {
          label: m.common.connection.waitingForDevice,
          dotClass: 'bg-studio-subtle',
          textClass: 'text-studio-muted',
        },
);

let ambientVuLevel = $derived.by(() => {
  const snap = deviceStore.snapshot;
  if (!snap.connected || snap.muted || snap.masterVolume === 0 || !snap.vu) {
    return 0;
  }
  const raw = Math.max(snap.vu.left_peak, snap.vu.right_peak, snap.vu.average_peak);
  return Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
});

function isEditableKeyboardTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (target.isContentEditable) return true;
  return Boolean(target.closest('[contenteditable="true"], [role="textbox"]'));
}

function handleMainKeydown(event: KeyboardEvent): void {
  if (
    import.meta.env.DEV &&
    (event.metaKey || event.ctrlKey) &&
    event.shiftKey &&
    !event.altKey &&
    event.key.toLowerCase() === 'd' &&
    !isEditableKeyboardTarget(event.target)
  ) {
    event.preventDefault();
    toggleDevLabDrawer();
    return;
  }

  if (!isMobileShell && resolvedPlatform.supportsGlobalShortcuts) {
    if (automationStore.handleWindowKeydown(event)) {
      return;
    }
  }
  // 统一跳过输入框，触发 Konami 超频烟花解锁与 snow/xmas/gift/sakura 秘密口令。
  themeStore.handleGlobalKeydown(event);
}

function handleMobileTabChange(nextTab: MobileTabId): void {
  if (isOtaNavLocked) return;
  deviceStore.activeSection = mapMobileTabToNavSection(nextTab, mobileDeviceHubSubpage);
}

function handleDeviceHubSubpageChange(nextSubpage: MobileDeviceHubSubpage): void {
  if (isOtaNavLocked) return;
  mobileDeviceHubSubpage = nextSubpage;
  deviceStore.activeSection = nextSubpage;
}
</script>

<svelte:window onkeydown={handleMainKeydown} />
<LiquidGlassDefs />

{#if isMobileShell}
  <MobileShell
    activeTab={activeMobileTab}
    onTabChange={handleMobileTabChange}
    title={mobileHeaderTitle}
    connected={deviceStore.isOnline}
    hasError={Boolean(deviceStore.hardwareError)}
    trackLabel={mobileTrackLabel}
    trackTone={mobileTrackTone}
    ledHex={deviceStore.effectiveLedHex}
    locale={i18nStore.locale}
    tabs={mobileTabs}
    dockLocked={isOtaNavLocked}
    onStatusClick={() => (mobileStatusSheetOpen = true)}
  >
    <ToastStack />

    {#if activeMobileTab === 'console'}
      <ConsoleView />
    {:else if activeMobileTab === 'eq_community'}
      <EqCommunityView />
    {:else if activeMobileTab === 'device_hub'}
      <div data-testid="mobile-device-hub" class="space-y-3">
        <div data-testid="mobile-device-hub-segment" class="w-full">
          <LiquidGlassSegment
            items={DEVICE_HUB_SUBPAGES}
            value={mobileDeviceHubSubpage}
            layout="equal"
            role="tablist"
            ariaLabel={i18nStore.locale === 'en-US'
              ? 'Light, sleep and firmware'
              : '灯光休眠与固件升级'}
            slotName="mobile-device-hub-tabs"
            accent="cyan"
            disabled={isOtaNavLocked}
            class="w-full [--lg-seg-thumb-radius:12px]"
            trackClass="p-1"
            itemClass="flex min-h-[44px] items-center justify-center rounded-xl px-3 text-xs font-semibold"
            onChange={handleDeviceHubSubpageChange}
          >
            {#snippet item({ item: entry, active })}
              <span
                class={isOtaNavLocked
                  ? 'text-studio-disabled'
                  : active
                    ? 'text-accent-cyan'
                    : 'text-studio-muted'}
              >
                {entry.id === 'light_sleep'
                  ? m.common.nav.light_sleep.label
                  : m.common.nav.firmware.label}
              </span>
            {/snippet}
          </LiquidGlassSegment>
        </div>

        {#if mobileDeviceHubSubpage === 'light_sleep'}
          <LightSleepView />
        {:else}
          <FirmwareView />
        {/if}
      </div>
    {:else}
      <SettingsView />
    {/if}
  </MobileShell>

  <!-- 移动顶栏状态详情 Sheet：连接状态、固件轨道与预览轨道切换 -->
  <MobileBottomSheet
    open={mobileStatusSheetOpen}
    onOpenChange={(next) => (mobileStatusSheetOpen = next)}
    title={deviceStore.isOnline ? deviceStore.snapshot.deviceName : m.common.firmwareBadge.offlineLabel}
    subtitle={deviceStore.isOnline ? mobileTrackCopy.label : m.common.firmwareBadge.offlineSummary}
    testId="mobile-status-sheet"
  >
    <div class="space-y-3">
      <div class="grid grid-cols-2 gap-2 text-xs">
        <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-3">
          <div class="text-[10.5px] text-studio-muted">{m.firmware.currentVersionLabel}</div>
          <div class="mt-1 font-mono font-semibold text-studio-ink">
            {deviceStore.isOnline
              ? deviceStore.snapshot.firmwareVersion || mobileTrackCopy.shortLabel
              : m.common.connection.disconnected}
          </div>
        </div>
        <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-3">
          <div class="text-[10.5px] text-studio-muted">{m.console.inputMatrix.title}</div>
          <div class="mt-1 font-semibold text-studio-ink">
            {deviceStore.isOnline
              ? m.common.inputs[deviceStore.snapshot.inputSource].label
              : m.common.connection.disconnected}
          </div>
        </div>
      </div>

      {#if deviceStore.isPreviewMode}
        <div class="space-y-1.5 rounded-xl border border-studio-border-soft bg-studio-surface p-3">
          <div class="text-[11px] font-semibold text-studio-muted">
            {m.common.firmwareBadge.previewGroupAriaLabel}
          </div>
          <LiquidGlassSegment
            items={PREVIEW_TRACK_ITEMS}
            value={deviceStore.snapshot.firmwareTrack}
            layout="equal"
            role="radiogroup"
            ariaLabel={m.common.firmwareBadge.previewGroupAriaLabel}
            slotName="mobile-status-preview-tracks"
            accent="cyan"
            itemClass="flex min-h-[40px] items-center justify-center rounded-lg px-2 text-xs font-semibold"
            onChange={(track) => {
              if (!deviceStore.hydrated) return;
              void deviceStore.switchFirmwareTrackPreview(track);
            }}
          >
            {#snippet item({ item: entry, active })}
              <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
                {m.common.firmwareTracks[entry.id].shortLabel}
              </span>
            {/snippet}
          </LiquidGlassSegment>
        </div>
      {/if}

      <button
        type="button"
        disabled={isOtaNavLocked}
        onclick={() => {
          mobileStatusSheetOpen = false;
          handleDeviceHubSubpageChange('firmware');
        }}
        class="studio-btn-primary studio-focus-ring studio-disabled-accent flex min-h-[44px] w-full items-center justify-center rounded-xl bg-accent-amber px-4 text-xs font-semibold text-studio-on-accent"
      >
        {m.common.nav.firmware.label}
      </button>
    </div>
  </MobileBottomSheet>
{:else if !__MM3A_MOBILE_BUILD__}
  <div class="studio-window-shell flex h-screen w-screen flex-col overflow-hidden bg-studio-bg text-studio-ink">
    {#if themeStore.activeThemeId === 'vdsf-overdrive'}
      <div class="vdsf-overdrive-ribbon h-0.5 w-full shrink-0" aria-hidden="true"></div>
    {/if}

    <div class="flex min-h-0 flex-1 overflow-hidden">
      <aside
        data-testid="studio-sidebar"
        class="studio-glass-chrome studio-sidebar-shell hidden w-64 shrink-0 flex-col border-r border-studio-border bg-studio-surface md:flex"
      >
        {#if isMacDesktopTauri}
          <!-- macOS Overlay 标题栏交通灯专属安全拖拽区（普通浏览器不渲染，保持 14 视图 Δ = 0 px） -->
          <div
            data-tauri-drag-region
            data-testid="macos-traffic-light-safe-bar"
            class="h-9 w-full shrink-0 select-none"
            aria-hidden="true"
          ></div>
        {/if}
        <button
          type="button"
          onclick={() => themeStore.tapBrandBadge()}
          title={m.common.brandBadgeTooltip}
          class="studio-focus-ring flex w-full items-center gap-3 border-b border-studio-border-soft px-4 py-4 text-left transition-colors hover:bg-studio-panel/60"
        >
          <BrandMark size={34} ledHex={deviceStore.effectiveLedHex} />
          <div class="min-w-0">
            <div class="flex items-center gap-1.5">
              <h1 class="text-sm font-bold tracking-tight text-studio-ink">{m.common.appName}</h1>
              <span class="rounded bg-accent-rose/15 px-1.5 py-0.5 font-mono text-[9px] font-semibold text-accent-rose">
                VDSF
              </span>
            </div>
            <p class="truncate font-mono text-[10px] text-studio-muted">
              {m.common.brandTagline}
            </p>
          </div>
        </button>

        <nav
          class="flex-1 overflow-y-auto p-3"
          aria-label={m.common.mainNavAriaLabel}
        >
          <LiquidGlassSegment
            items={visibleNavItems}
            value={deviceStore.activeSection}
            orientation="vertical"
            bare
            emitNavId
            role="navigation"
            ariaLabel={m.common.mainNavAriaLabel}
            slotName="main-nav-rail"
            accent="amber"
            trackClass="gap-1"
            itemClass="flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left"
            onChange={(next) => (deviceStore.activeSection = next)}
          >
            {#snippet item({ item: entry, active, hovered })}
              <span
                class={active
                  ? 'text-accent-amber'
                  : hovered
                    ? 'text-studio-ink'
                    : 'text-studio-subtle'}
              >
                {#if entry.id === 'console'}
                  <Radio class="h-4 w-4" />
                {:else if entry.id === 'eq_community'}
                  <Sliders class="h-4 w-4" />
                {:else if entry.id === 'light_sleep'}
                  <Lightbulb class="h-4 w-4" />
                {:else if entry.id === 'firmware'}
                  <Cpu class="h-4 w-4" />
                {:else if entry.id === 'automation'}
                  <Keyboard class="h-4 w-4" />
                {:else if entry.id === 'settings'}
                  <Settings class="h-4 w-4" />
                {:else}
                  <Terminal class="h-4 w-4" />
                {/if}
              </span>
              <div class="min-w-0 flex-1">
                <div
                  class={`truncate text-xs font-semibold ${
                    active || hovered ? 'text-studio-ink' : 'text-studio-muted'
                  }`}
                >
                  {m.common.nav[entry.id].label}
                </div>
                <div class="truncate text-[10px] text-studio-subtle">
                  {m.common.nav[entry.id].subtitle}
                </div>
              </div>
            {/snippet}
          </LiquidGlassSegment>
        </nav>

        <div class="shrink-0 space-y-2 border-t border-studio-border p-3">
          {#if resolvedPlatform.supportsDesktopMascot}
            <div
              data-testid="studio-assistant-slot-shell"
              class="shrink-0"
              style={`height:${assistantSlotHeightPx}px;`}
            >
              {#if LazyAcousticAssistantSlot}
                <LazyAcousticAssistantSlot />
              {:else}
                <div
                  aria-hidden="true"
                  class="h-full w-full rounded-xl border border-studio-border bg-studio-bg/85"
                ></div>
              {/if}
            </div>
          {/if}

          <div
            data-testid="studio-device-status"
            class="rounded-xl border border-studio-border bg-studio-bg/80 p-3"
          >
            <div class="flex items-center justify-between text-xs">
              <span class={`inline-flex items-center gap-1.5 font-medium ${connectionStatus.textClass}`}>
                <span class={`h-2 w-2 rounded-full ${connectionStatus.dotClass}`}></span>
                {connectionStatus.label}
              </span>
              {#if deviceStore.snapshot.connected}
                <Wifi class="h-3.5 w-3.5 text-studio-subtle" />
              {:else}
                <WifiOff class="h-3.5 w-3.5 text-studio-subtle" />
              {/if}
            </div>
            <div class="mt-1.5 flex items-center justify-between text-[11px] text-studio-muted">
              <span>
                {deviceStore.isPreviewMode
                  ? m.common.connection.devPreview
                  : m.common.connection.nativeOs(resolvedPlatform.os)}
              </span>
              <span>
                {deviceStore.snapshot.connected
                  ? m.common.inputs[deviceStore.snapshot.inputSource].label
                  : m.common.connection.disconnected}
              </span>
            </div>
          </div>
        </div>
      </aside>

      <div class="flex min-w-0 flex-1 flex-col overflow-hidden">
        <header
          {@attach attachGlassPointerSpecular}
          data-testid="studio-header"
          data-tauri-drag-region={isMacDesktopTauri ? '' : undefined}
          class="safe-top studio-macos-header-offset studio-surface-glass studio-glass-chrome shrink-0 border-b border-studio-border bg-studio-surface/90 px-4 pb-3 backdrop-blur-md xl:px-6"
        >
          <div
            data-tauri-drag-region={isMacDesktopTauri ? '' : undefined}
            class="flex flex-row items-center justify-between gap-3 xl:gap-4"
          >
            <div
              data-tauri-drag-region={isMacDesktopTauri ? '' : undefined}
              class="flex min-w-0 flex-1 items-center gap-2.5"
            >
              <button
                type="button"
                data-tauri-drag-region="false"
                onclick={() => themeStore.tapBrandBadge()}
                class="shrink-0 md:hidden"
                aria-label={m.common.brandBadgeAriaLabel}
              >
                <BrandMark size={28} ledHex={deviceStore.effectiveLedHex} />
              </button>
              <div data-tauri-drag-region={isMacDesktopTauri ? '' : undefined} class="min-w-0">
                <h2
                  data-tauri-drag-region={isMacDesktopTauri ? '' : undefined}
                  class="truncate text-base font-bold tracking-tight text-studio-ink"
                >
                  {currentNav.label}
                </h2>
                <p
                  data-tauri-drag-region={isMacDesktopTauri ? '' : undefined}
                  class="truncate text-xs text-studio-muted"
                >
                  {currentNav.subtitle}
                </p>
              </div>
            </div>

            <div
              data-tauri-drag-region="false"
              class="flex min-w-0 shrink-0 items-center gap-2"
            >
              <button
                type="button"
                onclick={() => themeStore.togglePureMonitorMode()}
                title={themeStore.pureMonitorMode
                  ? m.common.pureMonitor.expandTooltip
                  : m.common.pureMonitor.enableTooltip}
                class="inline-flex min-h-9 items-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-2.5 py-1.5 text-xs font-medium text-studio-muted transition-colors hover:text-studio-ink md:hidden"
              >
                {#if themeStore.pureMonitorMode}
                  <Eye class="h-3.5 w-3.5" />
                  <span>{m.common.pureMonitor.expandShort}</span>
                {:else}
                  <EyeOff class="h-3.5 w-3.5" />
                  <span>{m.common.pureMonitor.enableShort}</span>
                {/if}
              </button>

              <FirmwareBadge />
            </div>
          </div>
        </header>

        <ToastStack />

        <main
          data-testid="studio-main"
          class="safe-main-bottom studio-main-canvas studio-scroll-stable flex-1 overflow-y-auto px-4 py-4 xl:px-6 xl:py-5"
        >
          {#key deviceStore.activeSection}
            <div class="studio-view-enter">
              {#if deviceStore.activeSection === 'console'}
                <ConsoleView />
              {:else if deviceStore.activeSection === 'eq_community'}
                <EqCommunityView />
              {:else if deviceStore.activeSection === 'light_sleep'}
                <LightSleepView />
              {:else if deviceStore.activeSection === 'firmware'}
                <FirmwareView />
              {:else if deviceStore.activeSection === 'automation'}
                {#if LazyAutomationView}
                  <LazyAutomationView />
                {/if}
              {:else if deviceStore.activeSection === 'settings'}
                <SettingsView />
              {:else if LazyDebugView}
                <LazyDebugView />
              {/if}
            </div>
          {/key}
        </main>

        <nav
          class="safe-bottom studio-surface-glass studio-glass-chrome fixed right-0 bottom-0 left-0 z-30 border-t border-studio-border bg-studio-surface/95 px-1 pt-1.5 backdrop-blur-md md:hidden"
          aria-label={m.common.mobileNavAriaLabel}
        >
          <LiquidGlassSegment
            items={visibleNavItems}
            value={deviceStore.activeSection}
            orientation="horizontal"
            bare
            role="navigation"
            ariaLabel={m.common.mobileNavAriaLabel}
            slotName="mobile-nav-rail"
            accent="amber"
            trackClass="w-full gap-0.5"
            itemClass="flex min-h-11 min-w-11 flex-col items-center justify-center gap-0.5 rounded-lg py-1 text-center text-[10px] font-medium"
            onChange={(next) => (deviceStore.activeSection = next)}
          >
            {#snippet item({ item: entry, active })}
              <span class={active ? 'text-accent-amber' : 'text-studio-muted'}>
                {#if entry.id === 'console'}
                  <Radio class="h-4 w-4" />
                {:else if entry.id === 'eq_community'}
                  <Sliders class="h-4 w-4" />
                {:else if entry.id === 'light_sleep'}
                  <Lightbulb class="h-4 w-4" />
                {:else if entry.id === 'firmware'}
                  <Cpu class="h-4 w-4" />
                {:else if entry.id === 'automation'}
                  <Keyboard class="h-4 w-4" />
                {:else if entry.id === 'settings'}
                  <Settings class="h-4 w-4" />
                {:else}
                  <Terminal class="h-4 w-4" />
                {/if}
              </span>
              <span class={active ? 'text-accent-amber' : 'text-studio-muted'}>
                {m.common.nav[entry.id].mobileLabel}
              </span>
            {/snippet}
          </LiquidGlassSegment>
        </nav>
      </div>
    </div>

    {#if resolvedPlatform.supportsAmbientParticles && LazyAmbientEffectsCanvas}
      <LazyAmbientEffectsCanvas vuLevel={ambientVuLevel} />
    {/if}
    {#if resolvedPlatform.supportsDesktopMascot && LazyMascotCustomizerModal}
      <LazyMascotCustomizerModal />
    {/if}
  </div>
{/if}

{#if import.meta.env.DEV}
  <!-- 非生产环境开发实验抽屉触发徽章（独立定位，绝不占正常文档流，生产构建 0 字节树摇） -->
  <button
    type="button"
    data-testid="dev-lab-trigger"
    aria-label="Toggle Studio Dev Lab (Cmd/Ctrl+Shift+D)"
    title="Dev Lab (⌘⇧D / Ctrl+Shift+D)"
    onclick={toggleDevLabDrawer}
    class={`studio-focus-ring fixed right-3 z-40 rounded-full border border-studio-border/80 bg-studio-surface/85 px-2.5 py-1 font-mono text-[10px] font-bold tracking-wider text-studio-muted shadow-sm backdrop-blur-md transition-colors hover:border-accent-cyan/60 hover:text-accent-cyan ${
      isMobileShell ? 'bottom-[86px]' : 'bottom-3'
    }`}
  >
    DEV
  </button>

  {#if devLabOpen && LazyDevLabDrawer}
    <LazyDevLabDrawer open={devLabOpen} onClose={() => (devLabOpen = false)} />
  {/if}
{/if}
