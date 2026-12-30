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
import { onMount } from 'svelte';
import AcousticAssistantSlot from './components/AcousticAssistantSlot.svelte';
import AutomationView from './components/AutomationView.svelte';
import BrandMark from './components/BrandMark.svelte';
import ConsoleView from './components/ConsoleView.svelte';
import DebugView from './components/DebugView.svelte';
import EqCommunityView from './components/EqCommunityView.svelte';
import FirmwareBadge from './components/FirmwareBadge.svelte';
import FirmwareView from './components/FirmwareView.svelte';
import LightSleepView from './components/LightSleepView.svelte';
import LiquidGlassDefs from './components/LiquidGlassDefs.svelte';
import FloatingMascot from './components/mascot/FloatingMascot.svelte';
import MascotCustomizerModal from './components/mascot/MascotCustomizerModal.svelte';
import SettingsView from './components/SettingsView.svelte';
import { LiquidGlassSegment, ToastStack } from './components/ui';
import { attachGlassPointerSpecular } from './lib/glass-pointer';
import {
  automationStore,
  deviceStore,
  i18nStore,
  mountStudioStores,
  themeStore,
  unmountStudioStores,
} from './lib/stores';
import type { NavSection } from './lib/types';

const ALL_NAV_IDS: ReadonlyArray<{ id: NavSection; desktopOnly?: boolean }> = [
  { id: 'console' },
  { id: 'eq_community' },
  { id: 'light_sleep' },
  { id: 'firmware' },
  { id: 'automation', desktopOnly: true },
  { id: 'settings' },
  { id: 'debug', desktopOnly: true },
];

onMount(() => {
  void mountStudioStores('main');
  return () => {
    unmountStudioStores();
  };
});

$effect(() => {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.os = deviceStore.platform.os;
  }
});

let m = $derived(i18nStore.m);

let visibleNavItems = $derived(
  (deviceStore.platform.isMobile
    ? ALL_NAV_IDS.filter((item) => !item.desktopOnly)
    : ALL_NAV_IDS
  ).map((item) => ({
    id: item.id,
    ...m.common.nav[item.id],
  })),
);

let currentNav = $derived(
  visibleNavItems.find((item) => item.id === deviceStore.activeSection) ?? visibleNavItems[0],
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

function handleMainKeydown(event: KeyboardEvent): void {
  if (automationStore.handleWindowKeydown(event)) {
    return;
  }
  themeStore.handleGlobalKeydown(event);
}
</script>

<svelte:window onkeydown={handleMainKeydown} />
<LiquidGlassDefs />

<div class="studio-window-shell flex h-screen w-screen flex-col overflow-hidden bg-studio-bg text-studio-ink">
  {#if themeStore.activeThemeId === 'vdsf-overdrive'}
    <div class="vdsf-overdrive-ribbon h-0.5 w-full shrink-0" aria-hidden="true"></div>
  {/if}

  <div class="flex min-h-0 flex-1 overflow-hidden">
    <aside
      data-testid="studio-sidebar"
      class="studio-glass-chrome studio-sidebar-shell hidden w-64 shrink-0 flex-col border-r border-studio-border bg-studio-surface md:flex"
    >
      <button
        type="button"
        onclick={() => themeStore.tapBrandBadge()}
        title={m.common.brandBadgeTooltip}
        class="studio-macos-brand-offset studio-focus-ring flex w-full items-center gap-3 border-b border-studio-border-soft px-4 py-4 text-left transition-colors hover:bg-studio-panel/60"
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
        <AcousticAssistantSlot />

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
                : m.common.connection.nativeOs(deviceStore.platform.os)}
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
        class="safe-top studio-surface-glass studio-glass-chrome shrink-0 border-b border-studio-border bg-studio-surface/90 px-4 pb-3 backdrop-blur-md"
      >
        <div class="flex flex-col gap-2.5 lg:flex-row lg:items-center lg:justify-between">
          <div class="flex min-w-0 items-center gap-2.5">
            <button
              type="button"
              onclick={() => themeStore.tapBrandBadge()}
              class="shrink-0 md:hidden"
              aria-label={m.common.brandBadgeAriaLabel}
            >
              <BrandMark size={28} ledHex={deviceStore.effectiveLedHex} />
            </button>
            <div class="min-w-0">
              <h2 class="truncate text-base font-bold tracking-tight text-studio-ink">
                {currentNav.label}
              </h2>
              <p class="truncate text-xs text-studio-muted">{currentNav.subtitle}</p>
            </div>
          </div>

          <div class="flex shrink-0 flex-wrap items-center gap-1.5 xl:flex-nowrap xl:gap-2">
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
        class="safe-main-bottom studio-scroll-stable flex-1 overflow-y-auto px-4 py-4 xl:px-6 xl:py-5"
      >
        {#if deviceStore.activeSection === 'console'}
          <ConsoleView />
        {:else if deviceStore.activeSection === 'eq_community'}
          <EqCommunityView />
        {:else if deviceStore.activeSection === 'light_sleep'}
          <LightSleepView />
        {:else if deviceStore.activeSection === 'firmware'}
          <FirmwareView />
        {:else if deviceStore.activeSection === 'automation'}
          <AutomationView />
        {:else if deviceStore.activeSection === 'settings'}
          <SettingsView />
        {:else}
          <DebugView />
        {/if}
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

  <FloatingMascot />
  <MascotCustomizerModal />
</div>
