<script lang="ts">
import { Cpu, Keyboard, Lightbulb, Radio, Sliders, Terminal, Wifi } from '@lucide/svelte';
import AutomationView from './components/AutomationView.svelte';
import BrandMark from './components/BrandMark.svelte';
import ConsoleView from './components/ConsoleView.svelte';
import DebugView from './components/DebugView.svelte';
import EqCommunityView from './components/EqCommunityView.svelte';
import FirmwareBadge from './components/FirmwareBadge.svelte';
import FirmwareView from './components/FirmwareView.svelte';
import LightSleepView from './components/LightSleepView.svelte';
import { studio } from './lib/studio.svelte';
import type { NavSection } from './lib/types';

const NAV_ITEMS: Array<{
  id: NavSection;
  label: string;
  mobileLabel: string;
  subtitle: string;
}> = [
  { id: 'console', label: '主控台', mobileLabel: '主控', subtitle: '输入源 · 增益 · 实时电平' },
  {
    id: 'eq_community',
    label: '调音与官方社区',
    mobileLabel: '调音',
    subtitle: '8段 PEQ · MOONDROP Hub',
  },
  {
    id: 'light_sleep',
    label: '灯光与休眠',
    mobileLabel: '灯休',
    subtitle: 'WS2812B · 休眠 · Labs',
  },
  {
    id: 'firmware',
    label: '固件与刷写',
    mobileLabel: '固件',
    subtitle: 'v2-full / v2-lite / 回滚',
  },
  { id: 'debug', label: '免拆调试台', mobileLabel: '调试', subtitle: 'ACM8625S I2C · 日志帧' },
  {
    id: 'automation',
    label: '快捷键与联动',
    mobileLabel: '联动',
    subtitle: '热键 · 场景 · CLI · 托盘',
  },
];

$effect(() => {
  void studio.init();
  return () => {
    studio.destroy();
  };
});

let currentNav = $derived(
  NAV_ITEMS.find((item) => item.id === studio.activeSection) ?? NAV_ITEMS[0],
);
</script>

<div class="flex h-screen w-screen overflow-hidden bg-studio-bg text-studio-ink">
  <!-- Desktop Left Navigation Rail -->
  <aside class="hidden w-64 shrink-0 flex-col border-r border-studio-border bg-studio-surface md:flex">
    <div class="flex items-center gap-3 border-b border-studio-border px-4 py-4">
      <BrandMark size={34} ledHex={studio.effectiveLedHex} />
      <div class="min-w-0">
        <h1 class="text-sm font-bold tracking-tight text-studio-ink">MM3A Studio</h1>
        <p class="truncate font-mono text-[10px] text-studio-muted">
          MOONDROP MONITOR CONSOLE
        </p>
      </div>
    </div>

    <nav class="flex-1 space-y-1 overflow-y-auto p-3" aria-label="主功能导航">
      {#each NAV_ITEMS as item (item.id)}
        <button
          type="button"
          onclick={() => (studio.activeSection = item.id)}
          class={`flex w-full items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition-all ${
            studio.activeSection === item.id
              ? 'border-accent-amber/50 bg-accent-amber/12 text-studio-ink'
              : 'border-transparent text-studio-muted hover:bg-studio-panel hover:text-studio-ink'
          }`}
        >
          <span class={studio.activeSection === item.id ? 'text-accent-amber' : 'text-studio-subtle'}>
            {#if item.id === 'console'}
              <Radio class="h-4 w-4" />
            {:else if item.id === 'eq_community'}
              <Sliders class="h-4 w-4" />
            {:else if item.id === 'light_sleep'}
              <Lightbulb class="h-4 w-4" />
            {:else if item.id === 'firmware'}
              <Cpu class="h-4 w-4" />
            {:else if item.id === 'debug'}
              <Terminal class="h-4 w-4" />
            {:else}
              <Keyboard class="h-4 w-4" />
            {/if}
          </span>
          <div class="min-w-0 flex-1">
            <div class="truncate text-xs font-semibold">{item.label}</div>
            <div class="truncate text-[10px] text-studio-subtle">{item.subtitle}</div>
          </div>
        </button>
      {/each}
    </nav>

    <!-- Bottom Device Connection Status Card -->
    <div class="border-t border-studio-border p-3">
      <div class="rounded-xl border border-studio-border bg-studio-bg/80 p-3">
        <div class="flex items-center justify-between text-xs">
          <span class="inline-flex items-center gap-1.5 font-medium text-accent-emerald">
            <span class="h-2 w-2 rounded-full bg-accent-emerald shadow-[0_0_8px_rgba(16,185,129,0.85)]"></span>
            {studio.snapshot.deviceName}
          </span>
          <Wifi class="h-3.5 w-3.5 text-studio-subtle" />
        </div>
        <div class="mt-1.5 flex items-center justify-between font-mono text-[10px] text-studio-muted">
          <span>{studio.runtimeLabel}</span>
          <span>{studio.snapshot.stream.usbVidPid}</span>
        </div>
      </div>
    </div>
  </aside>

  <!-- Main Content Column -->
  <div class="flex min-w-0 flex-1 flex-col overflow-hidden">
    <!-- Top Studio Header -->
    <header class="shrink-0 border-b border-studio-border bg-studio-surface/85 px-4 py-3 backdrop-blur-md">
      <div class="flex flex-col gap-3 xl:flex-row xl:items-center xl:justify-between">
        <div class="flex items-center justify-between gap-3">
          <div class="flex items-center gap-2.5">
            <div class="md:hidden">
              <BrandMark size={28} ledHex={studio.effectiveLedHex} />
            </div>
            <div>
              <h2 class="text-base font-bold tracking-tight text-studio-ink">
                {currentNav.label}
              </h2>
              <p class="text-xs text-studio-muted">{currentNav.subtitle}</p>
            </div>
          </div>

          {#if studio.lastActionNotice}
            <span class="hidden rounded-full border border-studio-border bg-studio-bg px-3 py-1 text-[11px] text-studio-muted lg:inline-flex">
              {studio.lastActionNotice}
            </span>
          {/if}
        </div>

        <FirmwareBadge />
      </div>
    </header>

    <!-- Scrollable Section Workspace -->
    <main class="flex-1 overflow-y-auto px-4 py-4 pb-20 md:pb-6">
      <div class="mx-auto max-w-6xl">
        {#if studio.activeSection === 'console'}
          <ConsoleView />
        {:else if studio.activeSection === 'eq_community'}
          <EqCommunityView />
        {:else if studio.activeSection === 'light_sleep'}
          <LightSleepView />
        {:else if studio.activeSection === 'firmware'}
          <FirmwareView />
        {:else if studio.activeSection === 'debug'}
          <DebugView />
        {:else}
          <AutomationView />
        {/if}
      </div>
    </main>

    <!-- Mobile Responsive Bottom Tab Bar (<768px) -->
    <nav
      class="fixed right-0 bottom-0 left-0 z-30 grid grid-cols-6 border-t border-studio-border bg-studio-surface/95 px-1 py-1.5 backdrop-blur-md md:hidden"
      aria-label="移动端底部导航"
    >
      {#each NAV_ITEMS as item (item.id)}
        <button
          type="button"
          onclick={() => (studio.activeSection = item.id)}
          class={`flex flex-col items-center justify-center gap-0.5 rounded-lg py-1 text-[10px] font-medium transition-colors ${
            studio.activeSection === item.id ? 'text-accent-amber' : 'text-studio-muted'
          }`}
        >
          {#if item.id === 'console'}
            <Radio class="h-4 w-4" />
          {:else if item.id === 'eq_community'}
            <Sliders class="h-4 w-4" />
          {:else if item.id === 'light_sleep'}
            <Lightbulb class="h-4 w-4" />
          {:else if item.id === 'firmware'}
            <Cpu class="h-4 w-4" />
          {:else if item.id === 'debug'}
            <Terminal class="h-4 w-4" />
          {:else}
            <Keyboard class="h-4 w-4" />
          {/if}
          <span>{item.mobileLabel}</span>
        </button>
      {/each}
    </nav>
  </div>
</div>
