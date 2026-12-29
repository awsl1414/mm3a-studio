<script lang="ts">
import {
  AlertCircle,
  Cpu,
  Eye,
  EyeOff,
  Keyboard,
  Languages,
  Lightbulb,
  Moon,
  Radio,
  Sliders,
  Sparkles,
  Sun,
  Terminal,
  Wifi,
  WifiOff,
  X,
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
import { formatCommandError, type Messages } from './lib/i18n';
import {
  deviceStore,
  i18nStore,
  mountStudioStores,
  themeStore,
  unmountStudioStores,
} from './lib/stores';
import type { ActionNotice, NavSection } from './lib/types';

const ALL_NAV_IDS: ReadonlyArray<{ id: NavSection; desktopOnly?: boolean }> = [
  { id: 'console' },
  { id: 'eq_community' },
  { id: 'light_sleep' },
  { id: 'firmware' },
  { id: 'debug', desktopOnly: true },
  { id: 'automation', desktopOnly: true },
];

function formatActionNotice(notice: ActionNotice, m: Messages): string {
  const n = m.common.notices;
  switch (notice.kind) {
    case 'snapshot_refreshed':
      return n.snapshotRefreshed;
    case 'input_switched':
      return n.inputSwitched(m.common.inputs[notice.input].label);
    case 'mute_changed':
      return notice.muted ? n.muted : n.unmuted;
    case 'lr_reverse_changed':
      return notice.reversed ? n.lrReversed : n.lrRestored;
    case 'mono_downmix_changed':
      return notice.enabled ? n.monoEnabled : n.monoDisabled;
    case 'bt_game_mode_changed':
      return notice.enabled ? n.btGameEnabled : n.btGameDisabled;
    case 'eq_preset_applied':
      return n.eqPresetApplied;
    case 'community_preset_applied':
      return n.communityPresetApplied(m.eq.community.presets[notice.presetId].title);
    case 'community_remote_preset_applied':
      return n.communityPresetApplied(notice.title);
    case 'community_preset_failed':
      return n.communityPresetFailed;
    case 'community_signed_in':
      return n.communitySignedIn(m.eq.community.regions[notice.region]);
    case 'community_signed_out':
      return n.communitySignedOut;
    case 'community_preset_published':
      return n.communityPresetPublished(notice.title);
    case 'autoeq_applied':
      return n.autoeqApplied(m.eq.autoeq.targetCurves[notice.targetCurve]);
    case 'apo_imported':
      return n.apoImported(notice.bandCount);
    case 'apo_exported':
      return n.apoExported;
    case 'bt_pairing_entered':
      return n.btPairingEntered;
    case 'bt_pdl_cleared':
      return n.btPdlCleared;
    case 'bt_pair_cleared_and_powered_off':
      return n.btPairClearedAndPoweredOff;
    case 'multipoint_labs_changed':
      return notice.enabled ? n.multipointLabsEnabled : n.multipointLabsDisabled;
    case 'i2c_register_read':
      return n.i2cRegisterRead(notice.busAddress, notice.regHex);
    case 'i2c_register_written':
      return n.i2cRegisterWritten(notice.busAddress, notice.regHex);
    case 'debug_ram_snapshot_captured':
      return n.debugRamSnapshotCaptured;
    case 'boot_default_input_changed':
      return n.bootDefaultInputChanged(
        notice.source ? m.common.inputs[notice.source].label : n.followLastSource,
      );
    case 'firmware_preview_switched':
      return n.firmwarePreviewSwitched(m.common.firmwareTracks[notice.track].label);
    case 'theme_changed':
      return n.themeChanged(m.common.theme.items[notice.theme].label);
    case 'locale_changed':
      return n.localeChanged(m.common.locale.names[notice.locale]);
    case 'pure_monitor_changed':
      return notice.enabled ? n.pureMonitorEnabled : n.pureMonitorDisabled;
    case 'avatar_updated':
      return notice.custom ? n.avatarUpdated : n.avatarReset;
  }
}

onMount(() => {
  void mountStudioStores('main');
  return () => {
    unmountStudioStores();
  };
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

let currentThemeCopy = $derived(m.common.theme.items[themeStore.theme]);

let nextLocaleLabel = $derived(m.common.locale.names[i18nStore.nextLocale()]);

let connectionStatus = $derived(
  deviceStore.lastError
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

let formattedError = $derived(
  deviceStore.lastError ? formatCommandError(deviceStore.lastError, m, i18nStore.locale) : null,
);

let formattedNotice = $derived(
  deviceStore.lastActionNotice ? formatActionNotice(deviceStore.lastActionNotice, m) : null,
);

let activeGreeting = $derived(
  themeStore.temporalGreetingId ? m.easterEggs.greetings[themeStore.temporalGreetingId] : null,
);

let activeSecretQuote = $derived(
  themeStore.secretQuoteIndex !== null
    ? (m.easterEggs.secretQuotes[themeStore.secretQuoteIndex] ?? null)
    : null,
);
</script>

<svelte:window onkeydown={themeStore.handleGlobalKeydown} />

<div class="flex h-screen w-screen flex-col overflow-hidden bg-studio-bg text-studio-ink">
  {#if themeStore.theme === 'vdsf-overdrive'}
    <div class="vdsf-overdrive-ribbon h-0.5 w-full shrink-0" aria-hidden="true"></div>
  {/if}

  <div class="flex min-h-0 flex-1 overflow-hidden">
    <aside class="hidden w-64 shrink-0 flex-col border-r border-studio-border bg-studio-surface md:flex">
      <button
        type="button"
        onclick={() => themeStore.tapBrandBadge()}
        title={m.common.brandBadgeTooltip}
        class="flex w-full items-center gap-3 border-b border-studio-border px-4 py-4 text-left transition-colors hover:bg-studio-panel/60"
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

      <nav class="flex-1 space-y-1 overflow-y-auto p-3" aria-label={m.common.mainNavAriaLabel}>
        {#each visibleNavItems as item (item.id)}
          <button
            type="button"
            onclick={() => (deviceStore.activeSection = item.id)}
            class={`flex w-full items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition-all ${
              deviceStore.activeSection === item.id
                ? 'border-accent-amber/50 bg-accent-amber/12 text-studio-ink'
                : 'border-transparent text-studio-muted hover:bg-studio-panel hover:text-studio-ink'
            }`}
          >
            <span class={deviceStore.activeSection === item.id ? 'text-accent-amber' : 'text-studio-subtle'}>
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

      <div class="space-y-2 border-t border-studio-border p-3">
        <AcousticAssistantSlot />

        <div class="rounded-xl border border-studio-border bg-studio-bg/80 p-3">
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
          <div class="mt-1.5 flex items-center justify-between font-mono text-[10px] text-studio-muted">
            <span>
              {deviceStore.isPreviewMode
                ? m.common.connection.devPreview
                : m.common.connection.nativeOs(deviceStore.platform.os)}
            </span>
            <span>{deviceStore.snapshot.stream.linkLabel}</span>
          </div>
        </div>
      </div>
    </aside>

    <div class="flex min-w-0 flex-1 flex-col overflow-hidden">
      <header class="safe-top shrink-0 border-b border-studio-border bg-studio-surface/85 px-4 pb-3 backdrop-blur-md">
        <div class="flex flex-col gap-3 xl:flex-row xl:items-center xl:justify-between">
          <div class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-2.5">
              <button
                type="button"
                onclick={() => themeStore.tapBrandBadge()}
                class="md:hidden"
                aria-label={m.common.brandBadgeAriaLabel}
              >
                <BrandMark size={28} ledHex={deviceStore.effectiveLedHex} />
              </button>
              <div>
                <h2 class="text-base font-bold tracking-tight text-studio-ink">
                  {currentNav.label}
                </h2>
                <p class="text-xs text-studio-muted">{currentNav.subtitle}</p>
              </div>
            </div>

            {#if formattedNotice}
              <span class="hidden rounded-full border border-studio-border bg-studio-bg px-3 py-1 text-[11px] text-studio-muted lg:inline-flex">
                {formattedNotice}
              </span>
            {/if}
          </div>

          <div class="flex flex-wrap items-center gap-2">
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

            <button
              type="button"
              onclick={() => themeStore.toggleLocale()}
              title={m.common.locale.switchTooltip(nextLocaleLabel)}
              aria-label={m.common.locale.switchAriaLabel}
              class="inline-flex min-h-9 items-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-2.5 py-1.5 font-mono text-xs font-medium text-studio-ink transition-colors hover:border-accent-cyan/60 hover:bg-studio-panel"
            >
              <Languages class="h-3.5 w-3.5 text-accent-cyan" />
              <span>{m.common.locale.switchButtonShort}</span>
            </button>

            <button
              type="button"
              onclick={() => themeStore.cycleTheme()}
              title={m.common.theme.switchTooltip(currentThemeCopy.label, currentThemeCopy.subtitle)}
              class="inline-flex min-h-9 items-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-2.5 py-1.5 text-xs font-medium text-studio-ink transition-colors hover:border-accent-rose/60 hover:bg-studio-panel"
            >
              {#if themeStore.theme === 'sakura-sky'}
                <Sun class="h-3.5 w-3.5 text-accent-amber" />
              {:else if themeStore.theme === 'vdsf-overdrive'}
                <Sparkles class="h-3.5 w-3.5 text-accent-amber" />
              {:else}
                <Moon class="h-3.5 w-3.5 text-accent-cyan" />
              {/if}
              <span>{currentThemeCopy.label}</span>
            </button>

            <FirmwareBadge />
          </div>
        </div>

        {#if deviceStore.lastError && formattedError}
          <div
            role="alert"
            class="mt-2.5 flex items-center justify-between gap-2 rounded-xl border border-accent-rose/50 bg-accent-rose/12 px-3 py-2 text-xs text-studio-ink"
          >
            <div class="flex items-center gap-2 min-w-0">
              <AlertCircle class="h-4 w-4 shrink-0 text-accent-rose" />
              <span class="shrink-0 rounded bg-accent-rose/20 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-accent-rose">
                {deviceStore.lastError.code}
              </span>
              <span class="truncate text-[11px]">{formattedError}</span>
            </div>
            <button
              type="button"
              onclick={() => deviceStore.clearError()}
              aria-label={m.common.actions.closeErrorAriaLabel}
              class="shrink-0 rounded p-0.5 text-studio-subtle hover:text-studio-ink"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </div>
        {/if}

        {#if activeGreeting && !themeStore.temporalGreetingDismissed}
          <div class="mt-2.5 flex items-center justify-between gap-2 rounded-xl border border-accent-cyan/35 bg-accent-cyan/10 px-3 py-1.5 text-xs text-studio-ink">
            <div class="flex items-center gap-2 min-w-0">
              <span class="shrink-0 rounded-md bg-accent-cyan/20 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-accent-cyan">
                {activeGreeting.badge}
              </span>
              <span class="truncate text-[11px] text-studio-muted">{activeGreeting.message}</span>
            </div>
            <button
              type="button"
              onclick={() => themeStore.dismissTemporalGreeting()}
              aria-label={m.common.actions.dismissGreetingAriaLabel}
              class="shrink-0 rounded p-0.5 text-studio-subtle hover:text-studio-ink"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </div>
        {/if}

        {#if activeSecretQuote}
          <div class="mt-2.5 flex items-center justify-between gap-2 rounded-xl border border-accent-rose/45 bg-accent-rose/10 px-3 py-1.5 text-xs text-studio-ink">
            <div class="flex items-center gap-2 min-w-0">
              <Sparkles class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
              <span class="truncate text-[11px]">{activeSecretQuote}</span>
            </div>
            <button
              type="button"
              onclick={() => themeStore.dismissSecretQuote()}
              aria-label={m.common.actions.dismissQuoteAriaLabel}
              class="shrink-0 rounded p-0.5 text-studio-subtle hover:text-studio-ink"
            >
              <X class="h-3.5 w-3.5" />
            </button>
          </div>
        {/if}
      </header>

      <main class="safe-main-bottom flex-1 overflow-y-auto px-4 py-4">
        <div class="mx-auto max-w-6xl">
          {#if deviceStore.activeSection === 'console'}
            <ConsoleView />
          {:else if deviceStore.activeSection === 'eq_community'}
            <EqCommunityView />
          {:else if deviceStore.activeSection === 'light_sleep'}
            <LightSleepView />
          {:else if deviceStore.activeSection === 'firmware'}
            <FirmwareView />
          {:else if deviceStore.activeSection === 'debug'}
            <DebugView />
          {:else}
            <AutomationView />
          {/if}
        </div>
      </main>

      <nav
        class="safe-bottom fixed right-0 bottom-0 left-0 z-30 flex items-center justify-around border-t border-studio-border bg-studio-surface/95 px-1 pt-1.5 backdrop-blur-md md:hidden"
        aria-label={m.common.mobileNavAriaLabel}
      >
        {#each visibleNavItems as item (item.id)}
          <button
            type="button"
            onclick={() => (deviceStore.activeSection = item.id)}
            class={`flex min-h-11 min-w-11 flex-1 flex-col items-center justify-center gap-0.5 rounded-lg py-1 text-[10px] font-medium transition-colors ${
              deviceStore.activeSection === item.id ? 'text-accent-amber' : 'text-studio-muted'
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
</div>
