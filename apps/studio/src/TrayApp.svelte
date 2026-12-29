<script lang="ts">
import {
  ArrowLeftRight,
  ExternalLink,
  Gamepad2,
  Languages,
  Lightbulb,
  Moon,
  MoonStar,
  ShieldAlert,
  Sparkles,
  Sun,
  Volume2,
  VolumeX,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import BrandMark from './components/BrandMark.svelte';
import FirmwareBadge from './components/FirmwareBadge.svelte';
import {
  EQ_PRESETS,
  INPUT_SOURCES,
  LED_DEFAULTS,
  PEQ_LIMITS,
  SLEEP_UI_LIMITS,
  volumeStepToDb,
} from './lib/constants';
import { formatCommandError } from './lib/i18n';
import {
  deviceStore,
  i18nStore,
  mountStudioStores,
  themeStore,
  unmountStudioStores,
} from './lib/stores';

onMount(() => {
  void mountStudioStores('popover');
  return () => {
    unmountStudioStores();
  };
});

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') {
    void deviceStore.hideTrayWindow();
    return;
  }
  themeStore.handleGlobalKeydown(event);
}

function handleVolumeInput(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  deviceStore.previewMasterVolume(Number(target.value));
}

function handleVolumeCommit(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  void deviceStore.commitMasterVolume(Number(target.value));
}

let m = $derived(i18nStore.m);
let currentThemeCopy = $derived(m.common.theme.items[themeStore.theme]);
let nextLocaleLabel = $derived(m.common.locale.names[i18nStore.nextLocale()]);
let ledLit = $derived(deviceStore.displayedLedBrightness > LED_DEFAULTS.BRIGHTNESS_MIN);
let sampleRateKhz = $derived(
  (deviceStore.snapshot.stream.sampleRateHz / 1_000).toFixed(1).replace(/\.0$/, ''),
);
let displayedVolumeDb = $derived(volumeStepToDb(deviceStore.displayedVolume));
let connectionDotClass = $derived(
  deviceStore.lastError
    ? 'bg-accent-rose'
    : deviceStore.snapshot.connected
      ? 'bg-accent-emerald'
      : 'bg-studio-subtle',
);
let connectionTooltip = $derived(
  deviceStore.lastError
    ? formatCommandError(deviceStore.lastError, m, i18nStore.locale)
    : deviceStore.snapshot.connected
      ? m.common.connection.connected
      : m.common.connection.disconnected,
);
let sleepMinutes = $derived(
  deviceStore.snapshot.sleep.timeout_sec === 0
    ? SLEEP_UI_LIMITS.STOCK_DEFAULT_MINUTES
    : Math.max(
        1,
        Math.round(deviceStore.snapshot.sleep.timeout_sec / SLEEP_UI_LIMITS.SECONDS_PER_MINUTE),
      ),
);
let activeGreeting = $derived(
  themeStore.temporalGreetingId ? m.easterEggs.greetings[themeStore.temporalGreetingId] : null,
);
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="flex h-screen w-screen items-center justify-center bg-transparent p-1.5">
  <div
    class="flex h-full w-full max-w-[340px] max-h-[480px] flex-col justify-between overflow-hidden rounded-2xl border border-studio-border bg-studio-surface/96 p-3.5 text-studio-ink shadow-2xl backdrop-blur-xl"
  >
    <header class="flex items-center justify-between gap-2 border-b border-studio-border-soft pb-2.5">
      <div class="flex items-center gap-2 min-w-0">
        <BrandMark size={26} ledHex={deviceStore.effectiveLedHex} />
        <div class="min-w-0">
          <div class="flex items-center gap-1.5">
            <span class="truncate text-xs font-bold text-studio-ink">MM3A</span>
            <span
              class={`h-1.5 w-1.5 rounded-full ${connectionDotClass}`}
              title={connectionTooltip}
            ></span>
          </div>
          <p class="truncate font-mono text-[10px] text-studio-muted tabular-nums">
            {deviceStore.snapshot.stream.transport} · {deviceStore.snapshot.stream.bitDepth}b/{sampleRateKhz}kHz
          </p>
        </div>
      </div>

      <div class="flex items-center gap-1">
        <button
          type="button"
          onclick={() => themeStore.toggleLocale()}
          title={m.common.locale.switchTooltip(nextLocaleLabel)}
          aria-label={m.common.locale.switchAriaLabel}
          class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-1.5 py-1 font-mono text-[10px] font-medium text-studio-muted transition-colors hover:text-studio-ink"
        >
          <Languages class="h-3 w-3 text-accent-cyan" />
          <span>{i18nStore.locale === 'zh-CN' ? 'EN' : 'ZH'}</span>
        </button>

        <button
          type="button"
          onclick={() => themeStore.cycleTheme()}
          title={m.common.theme.compactSwitchTooltip(currentThemeCopy.label)}
          class="rounded-lg border border-studio-border bg-studio-bg p-1 text-studio-muted transition-colors hover:text-studio-ink"
        >
          {#if themeStore.theme === 'sakura-sky'}
            <Sun class="h-3.5 w-3.5 text-accent-amber" />
          {:else if themeStore.theme === 'vdsf-overdrive'}
            <Sparkles class="h-3.5 w-3.5 text-accent-amber" />
          {:else}
            <Moon class="h-3.5 w-3.5 text-accent-cyan" />
          {/if}
        </button>
        <FirmwareBadge compact />
      </div>
    </header>

    <section class="py-2">
      <div class="mb-1.5 flex items-center justify-between text-[10px] text-studio-subtle">
        <span>{m.common.tray.inputSwitchTitle}</span>
        <span class="font-mono text-studio-muted">
          {deviceStore.canSwitchInput
            ? m.common.inputs[deviceStore.snapshot.inputSource].label
            : m.common.requiresTrack.v2Lite}
        </span>
      </div>
      <div class="grid grid-cols-5 gap-1.5">
        {#each INPUT_SOURCES as source (source.id)}
          <button
            type="button"
            disabled={!deviceStore.canSwitchInput}
            onclick={() => void deviceStore.setInputSource(source.id)}
            class={`flex flex-col items-center gap-1 rounded-xl border py-2 transition-all disabled:cursor-not-allowed disabled:opacity-45 ${
              deviceStore.snapshot.inputSource === source.id
                ? 'border-accent-amber/70 bg-accent-amber/15 text-studio-ink'
                : 'border-studio-border bg-studio-bg/75 text-studio-muted hover:text-studio-ink'
            }`}
          >
            <span class={`h-2 w-2 rounded-full ${source.ledDotClass}`}></span>
            <span class="font-mono text-[10px] font-semibold">{source.shortLabel}</span>
          </button>
        {/each}
      </div>
    </section>

    <section class="rounded-xl border border-studio-border-soft bg-studio-bg/80 p-2.5">
      {#if deviceStore.flashWearOnPreGain}
        <div class="flex items-start gap-2 text-[11px] text-accent-rose">
          <ShieldAlert class="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>{m.common.tray.flashGuardShort}</span>
        </div>
      {:else}
        <div class="mb-2 flex items-center justify-between">
          <button
            type="button"
            onclick={() => void deviceStore.toggleMute()}
            class={`inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-medium transition-colors ${
              deviceStore.snapshot.muted
                ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
                : 'border-studio-border bg-studio-surface text-studio-ink hover:bg-studio-elevated'
            }`}
          >
            {#if deviceStore.snapshot.muted}
              <VolumeX class="h-3.5 w-3.5" />
              <span>{m.common.tray.mutedLabel}</span>
            {:else}
              <Volume2 class="h-3.5 w-3.5 text-accent-amber" />
              <span>{m.common.tray.masterVolumeLabel}</span>
            {/if}
          </button>

          <div class="font-mono text-xs tabular-nums">
            <span class="font-bold text-studio-ink">
              {deviceStore.displayedVolume}/{deviceStore.snapshot.masterVolumeMax}
            </span>
            <span class="ml-1 text-[10px] text-accent-amber">
              {displayedVolumeDb.toFixed(1)} dB
            </span>
          </div>
        </div>

        <input
          type="range"
          min="0"
          max={PEQ_LIMITS.MASTER_VOL_MAX}
          step="1"
          value={deviceStore.displayedVolume}
          oninput={handleVolumeInput}
          onchange={handleVolumeCommit}
          aria-label={m.common.tray.volumeSliderAriaLabel}
          class="studio-fader w-full"
        />
      {/if}
    </section>

    <section class="grid grid-cols-2 gap-1.5 py-2">
      <button
        type="button"
        disabled={!deviceStore.canReverseLr}
        onclick={() => void deviceStore.toggleLrReverse()}
        class={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium transition-colors disabled:opacity-45 ${
          deviceStore.snapshot.lrReverse
            ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
            : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
        }`}
      >
        <span class="inline-flex items-center gap-1.5">
          <ArrowLeftRight class="h-3.5 w-3.5" />
          {m.common.tray.lrSwap}
        </span>
        <span class="font-mono text-[10px]">
          {deviceStore.snapshot.lrReverse ? m.common.states.on : m.common.states.off}
        </span>
      </button>

      <button
        type="button"
        disabled={!deviceStore.canControlAutoSleep}
        onclick={() =>
          void deviceStore.updateSleep({
            auto_sleep_enabled: !deviceStore.snapshot.sleep.auto_sleep_enabled,
          })}
        class={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium transition-colors disabled:opacity-45 ${
          deviceStore.snapshot.sleep.auto_sleep_enabled
            ? 'border-accent-emerald/60 bg-accent-emerald/15 text-accent-emerald'
            : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
        }`}
      >
        <span class="inline-flex items-center gap-1.5">
          <MoonStar class="h-3.5 w-3.5" />
          {m.common.tray.autoSleep}
        </span>
        <span class="font-mono text-[10px]">
          {deviceStore.snapshot.sleep.auto_sleep_enabled
            ? m.common.tray.minutesShort(sleepMinutes)
            : m.common.states.off}
        </span>
      </button>

      <button
        type="button"
        onclick={() =>
          void deviceStore.updateLed({
            brightness: ledLit
              ? LED_DEFAULTS.BRIGHTNESS_MIN
              : deviceStore.canControlLedRgb
                ? LED_DEFAULTS.DEFAULT_BRIGHTNESS
                : LED_DEFAULTS.BRIGHTNESS_MAX,
            custom_rgb_enabled: false,
          })}
        class={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium transition-colors ${
          ledLit
            ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
            : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
        }`}
      >
        <span class="inline-flex items-center gap-1.5">
          <Lightbulb class="h-3.5 w-3.5" />
          {m.common.tray.indicatorLed}
        </span>
        <span class="font-mono text-[10px]">
          {ledLit ? m.common.states.on : m.common.tray.ledBlackout}
        </span>
      </button>

      <button
        type="button"
        onclick={() => void deviceStore.toggleBtGameMode()}
        class={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium transition-colors ${
          deviceStore.snapshot.btGameMode
            ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
            : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
        }`}
      >
        <span class="inline-flex items-center gap-1.5">
          <Gamepad2 class="h-3.5 w-3.5" />
          {m.common.tray.btGame60ms}
        </span>
        <span class="font-mono text-[10px]">
          {deviceStore.snapshot.btGameMode ? m.common.states.on : m.common.states.off}
        </span>
      </button>
    </section>

    <section class="pb-2">
      <div class="mb-1.5 text-[10px] text-studio-subtle">{m.common.tray.eqPresetTitle}</div>
      <div class="flex flex-wrap gap-1">
        {#each EQ_PRESETS.slice(0, 4) as preset (preset.id)}
          <button
            type="button"
            onclick={() => void deviceStore.setEqPreset(preset.id)}
            class={`rounded-lg border px-2 py-1 text-[11px] font-medium transition-colors ${
              deviceStore.snapshot.eqPreset === preset.id
                ? 'border-accent-cyan/70 bg-accent-cyan/15 text-accent-cyan'
                : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
            }`}
          >
            {m.common.eqPresets[preset.id].label}
          </button>
        {/each}
      </div>
    </section>

    <footer class="space-y-1.5 border-t border-studio-border-soft pt-2.5">
      {#if activeGreeting && !themeStore.temporalGreetingDismissed}
        <p class="truncate text-center text-[10px] text-accent-cyan">
          {activeGreeting.badge} · {activeGreeting.message}
        </p>
      {/if}
      <button
        type="button"
        onclick={() => void deviceStore.openMainWindow()}
        class="flex w-full items-center justify-center gap-2 rounded-xl bg-accent-amber px-3 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
      >
        <ExternalLink class="h-3.5 w-3.5" />
        <span>{m.common.tray.openMainConsole}</span>
      </button>
    </footer>
  </div>
</div>
