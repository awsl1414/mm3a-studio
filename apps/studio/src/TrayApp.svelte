<script lang="ts">
import {
  AlertCircle,
  ArrowLeftRight,
  ExternalLink,
  Gamepad2,
  GripHorizontal,
  Lightbulb,
  MoonStar,
  Pin,
  PinOff,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Volume2,
  VolumeX,
  WifiOff,
  X,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import BrandMark from './components/BrandMark.svelte';
import LiquidGlassDefs from './components/LiquidGlassDefs.svelte';
import { LiquidGlassSegment, StudioSlider } from './components/ui';
import VolumeStepControls from './components/VolumeStepControls.svelte';
import {
  EQ_PRESETS,
  INPUT_SOURCE_MAP,
  INPUT_SOURCES,
  LED_DEFAULTS,
  PEQ_LIMITS,
  SLEEP_UI_LIMITS,
  volumeStepToDb,
} from './lib/constants';
import { formatCommandError } from './lib/i18n';
import {
  automationStore,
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

$effect(() => {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.os = deviceStore.platform.os;
    document.documentElement.dataset.window = 'popover';
  }
});

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') {
    void deviceStore.hideTrayWindow();
    return;
  }
  if (automationStore.handleWindowKeydown(event)) {
    return;
  }
  themeStore.handleGlobalKeydown(event);
}

let m = $derived(i18nStore.m);
let isLinux = $derived(deviceStore.platform.os === 'linux');
let ledLit = $derived(deviceStore.displayedLedBrightness > LED_DEFAULTS.BRIGHTNESS_MIN);
let sampleRateKhz = $derived(
  (deviceStore.snapshot.stream.sampleRateHz / 1_000).toFixed(1).replace(/\.0$/, ''),
);
let displayedVolumeDb = $derived(volumeStepToDb(deviceStore.displayedVolume));
let formattedError = $derived(
  deviceStore.hardwareError
    ? formatCommandError(deviceStore.hardwareError, m, i18nStore.locale)
    : null,
);
let connectionDotClass = $derived(
  deviceStore.hardwareError
    ? 'bg-accent-rose'
    : deviceStore.snapshot.connected
      ? 'bg-accent-emerald'
      : 'bg-studio-subtle',
);
let connectionTooltip = $derived(
  formattedError ??
    (deviceStore.snapshot.connected
      ? m.common.connection.connected
      : m.common.connection.disconnected),
);
let sleepMinutes = $derived(
  deviceStore.snapshot.sleep.timeout_sec === 0
    ? SLEEP_UI_LIMITS.STOCK_DEFAULT_MINUTES
    : Math.max(
        1,
        Math.round(deviceStore.snapshot.sleep.timeout_sec / SLEEP_UI_LIMITS.SECONDS_PER_MINUTE),
      ),
);
let linuxUsbDenied = $derived(
  !deviceStore.isOnline && deviceStore.linuxUsbPermission?.state === 'permission_denied',
);
const trayInputItems = INPUT_SOURCES.map((source) => ({ id: source.id }));
const trayEqItems = EQ_PRESETS.slice(0, 4).map((preset) => ({ id: preset.id }));
let activeTrayEqPreset = $derived(
  deviceStore.isOnline && trayEqItems.some((item) => item.id === deviceStore.snapshot.eqPreset)
    ? deviceStore.snapshot.eqPreset
    : null,
);
</script>

<svelte:window onkeydown={handleKeydown} />
<LiquidGlassDefs />

<div class="h-screen w-screen overflow-hidden bg-transparent">
  <div
    data-testid="tray-popover-card"
    class={`studio-tray-surface flex h-full w-full flex-col justify-between overflow-hidden px-3.5 py-3 text-studio-ink ${
      isLinux ? 'rounded-none' : 'rounded-[20px]'
    }`}
  >
    <header
      data-tauri-drag-region
      aria-label={m.common.tray.dragHintAriaLabel}
      class="group flex shrink-0 cursor-grab items-center justify-between gap-2 border-b border-studio-border-soft pb-2.5 select-none active:cursor-grabbing"
    >
      <div data-tauri-drag-region class="flex min-w-0 flex-1 items-center gap-2.5">
        <BrandMark size={26} ledHex={deviceStore.effectiveLedHex} />
        <div data-tauri-drag-region class="min-w-0 flex-1">
          <div data-tauri-drag-region class="flex items-center gap-1.5">
            <span data-tauri-drag-region class="truncate text-xs font-bold tracking-tight text-studio-ink">
              MM3A
            </span>
            <span
              class={`h-1.5 w-1.5 shrink-0 rounded-full ${connectionDotClass}`}
              title={connectionTooltip}
            ></span>
            <GripHorizontal
              class="ml-0.5 h-3 w-3 shrink-0 text-studio-subtle transition-opacity group-hover:text-studio-muted"
              aria-hidden="true"
            />
          </div>
          <p
            data-tauri-drag-region
            class="truncate font-mono text-[10px] text-studio-muted tabular-nums"
          >
            {#if deviceStore.isOnline}
              {deviceStore.snapshot.stream.transport} · {deviceStore.snapshot.stream.bitDepth}b/{sampleRateKhz}kHz
            {:else}
              {m.common.connection.disconnected}
            {/if}
          </p>
        </div>
      </div>

      <div data-tauri-drag-region="false" class="flex shrink-0 items-center gap-1">
        <button
          type="button"
          data-tauri-drag-region="false"
          onclick={() => themeStore.setPopoverPinned(!themeStore.popoverPinned)}
          title={themeStore.popoverPinned ? m.common.tray.pinTooltip : m.common.tray.unpinTooltip}
          aria-label={themeStore.popoverPinned
            ? m.common.tray.pinTooltip
            : m.common.tray.unpinTooltip}
          aria-pressed={themeStore.popoverPinned}
          class={`studio-btn-glass studio-focus-ring rounded-lg border p-1.5 ${
            themeStore.popoverPinned
              ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
              : 'border-studio-border/80 bg-studio-bg/85 text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink'
          }`}
        >
          {#if themeStore.popoverPinned}
            <Pin class="h-3.5 w-3.5" />
          {:else}
            <PinOff class="h-3.5 w-3.5" />
          {/if}
        </button>

        <button
          type="button"
          data-tauri-drag-region="false"
          onclick={() => void deviceStore.hideTrayWindow()}
          title={m.common.actions.closeTrayAriaLabel}
          aria-label={m.common.actions.closeTrayAriaLabel}
          class="studio-btn-glass studio-focus-ring rounded-lg border border-studio-border/80 bg-studio-bg/85 p-1.5 text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
        >
          <X class="h-3.5 w-3.5" />
        </button>
      </div>
    </header>

    {#if deviceStore.hardwareError && formattedError}
      <div
        role="alert"
        class="mt-2 flex shrink-0 items-start justify-between gap-2 rounded-xl border border-accent-rose/50 bg-accent-rose/12 px-2.5 py-1.5 text-[11px] text-studio-ink"
      >
        <div class="flex min-w-0 items-start gap-1.5">
          <AlertCircle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-rose" />
          <span class="break-words leading-snug">{formattedError}</span>
        </div>
        <button
          type="button"
          onclick={() => deviceStore.clearError()}
          aria-label={m.common.actions.closeErrorAriaLabel}
          class="studio-focus-ring shrink-0 rounded p-0.5 text-studio-subtle hover:text-studio-ink"
        >
          <X class="h-3 w-3" />
        </button>
      </div>
    {/if}

    <div class="min-h-0 flex-1 space-y-3 overflow-y-auto py-3 pr-0.5">
      <section>
        <div class="mb-1.5 flex items-center justify-between text-[10.5px] text-studio-subtle">
          <span class="font-medium">{m.common.tray.inputSwitchTitle}</span>
          <span class="font-mono text-studio-muted">
            {#if !deviceStore.isOnline}
              {m.common.connection.disconnected}
            {:else if deviceStore.canSwitchInput}
              {m.common.inputs[deviceStore.snapshot.inputSource].label}
            {:else}
              {m.common.requiresTrack.v2Lite}
            {/if}
          </span>
        </div>
        <LiquidGlassSegment
          items={trayInputItems}
          value={deviceStore.isOnline ? deviceStore.snapshot.inputSource : null}
          role="radiogroup"
          ariaLabel={m.common.tray.inputSwitchTitle}
          slotName="tray-input-matrix"
          accent="amber"
          disabled={!deviceStore.canSwitchInput}
          trackClass="gap-1 p-1"
          itemClass="flex flex-col items-center justify-center gap-1 rounded-lg py-1.5 text-center"
          onChange={(next) => void deviceStore.setInputSource(next)}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={`h-2 w-2 rounded-full ring-1 ring-studio-border/80 ${INPUT_SOURCE_MAP[entry.id].ledDotClass}`}
            ></span>
            <span
              class={`font-mono text-[10px] font-semibold ${
                !deviceStore.canSwitchInput
                  ? 'text-studio-disabled'
                  : active
                    ? 'text-studio-ink'
                    : 'text-studio-muted'
              }`}
            >
              {INPUT_SOURCE_MAP[entry.id].shortLabel}
            </span>
          {/snippet}
        </LiquidGlassSegment>
      </section>

      <section class="rounded-xl border border-studio-border-soft bg-studio-panel/88 p-2.5">
        {#if !deviceStore.isOnline}
          <div class="space-y-2 text-[11px] text-studio-muted">
            <div class="flex items-start gap-2">
              {#if linuxUsbDenied}
                <ShieldAlert class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber" />
                <span class="leading-relaxed text-studio-ink">{m.common.tray.linuxUsbDeniedHint}</span>
              {:else}
                <WifiOff class="mt-0.5 h-3.5 w-3.5 shrink-0 text-studio-subtle" />
                <span class="leading-relaxed">{m.common.tray.offlineHint}</span>
              {/if}
            </div>
            <div class="flex flex-wrap items-center gap-1.5">
              {#if linuxUsbDenied}
                <button
                  type="button"
                  onclick={() => void deviceStore.focusMainWindowTab('settings')}
                  class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-lg bg-accent-amber px-2.5 py-1 text-[11px] font-semibold text-studio-on-accent"
                >
                  <ShieldCheck class="h-3 w-3" />
                  <span>{m.common.tray.authorizeUsbButton}</span>
                </button>
              {/if}
              <button
                type="button"
                onclick={() => void deviceStore.refreshSnapshot()}
                class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated"
              >
                <RefreshCw class="h-3 w-3 text-accent-cyan" />
                <span>{m.common.actions.retryConnect}</span>
              </button>
            </div>
          </div>
        {:else if deviceStore.showStockFlashGuard}
          <div class="flex items-start gap-2 text-[11px] text-accent-rose">
            <ShieldAlert class="mt-0.5 h-3.5 w-3.5 shrink-0" />
            <span class="leading-relaxed">{m.common.tray.flashGuardShort}</span>
          </div>
        {:else if deviceStore.isV2LiteUacVolumeOnly}
          <div class="flex items-start gap-2 text-[11px] text-accent-cyan">
            <Volume2 class="mt-0.5 h-3.5 w-3.5 shrink-0" />
            <span class="leading-relaxed">{m.common.tray.v2LiteUacHint}</span>
          </div>
        {:else}
          <div class="mb-2 flex items-center justify-between gap-1.5">
            <div class="flex min-w-0 items-center gap-1.5">
              <button
                type="button"
                disabled={!deviceStore.canControlMasterVolume}
                onclick={() => void deviceStore.toggleMute()}
                class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-medium ${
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

              <button
                type="button"
                disabled={!deviceStore.canControlMasterVolume}
                title={m.common.tray.volumeModeToggleTooltip}
                aria-label={m.common.tray.volumeModeToggleTooltip}
                onclick={() =>
                  deviceStore.setVolumeControlMode(
                    deviceStore.volumeControlMode === 'absolute' ? 'relative' : 'absolute',
                  )}
                class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center rounded-md border border-studio-border-soft bg-studio-bg/80 px-1.5 py-0.5 text-[10px] font-medium text-studio-muted hover:text-studio-ink"
              >
                {deviceStore.volumeControlMode === 'absolute'
                  ? m.common.tray.modeAbsoluteBadge
                  : m.common.tray.modeRelativeBadge}
              </button>
            </div>

            <div class="min-w-[6.25rem] text-right font-mono text-xs tabular-nums">
              <span class="font-bold text-studio-ink">
                {deviceStore.displayedVolume}/{deviceStore.snapshot.masterVolumeMax}
              </span>
              <span class="ml-1 text-[10px] text-accent-amber">
                {displayedVolumeDb.toFixed(1)} dB
              </span>
            </div>
          </div>

          <StudioSlider
            min={0}
            max={PEQ_LIMITS.MASTER_VOL_MAX}
            step={1}
            disabled={!deviceStore.canControlMasterVolume}
            value={deviceStore.displayedVolume}
            ariaLabel={m.common.tray.volumeSliderAriaLabel}
            accentColor="var(--color-accent-amber)"
            onpointerdown={() => deviceStore.beginVolumeDrag()}
            onpointerup={() => void deviceStore.endVolumeDrag()}
            onpointercancel={() => void deviceStore.endVolumeDrag()}
            oninput={(val) => deviceStore.previewMasterVolume(val)}
            onchange={(val) => void deviceStore.commitMasterVolume(val)}
          />

          <div class="mt-2">
            <VolumeStepControls compact showMuteButton={false} />
          </div>
        {/if}
      </section>

      <section
        data-liquid-segment-slot="tray-quick-toggles"
        class="grid grid-cols-2 gap-1.5"
      >
        <button
          type="button"
          disabled={!deviceStore.canReverseLr}
          aria-pressed={deviceStore.snapshot.lrReverse && deviceStore.canReverseLr}
          onclick={() => void deviceStore.toggleLrReverse()}
          class={`studio-btn-glass studio-focus-ring flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium ${
            !deviceStore.canReverseLr
              ? 'cursor-not-allowed border-studio-border-soft bg-studio-panel/65 text-studio-disabled'
              : deviceStore.snapshot.lrReverse
                ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
                : 'border-studio-border/80 bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
          }`}
        >
          <span class="inline-flex items-center gap-1.5 truncate">
            <ArrowLeftRight class="h-3.5 w-3.5 shrink-0" />
            <span class="truncate">{m.common.tray.lrSwap}</span>
          </span>
          <span class="shrink-0 font-mono text-[10px]">
            {#if !deviceStore.isOnline}
              --
            {:else}
              {deviceStore.snapshot.lrReverse ? m.common.states.on : m.common.states.off}
            {/if}
          </span>
        </button>

        <button
          type="button"
          disabled={!deviceStore.canControlAutoSleep}
          aria-pressed={deviceStore.snapshot.sleep.auto_sleep_enabled && deviceStore.canControlAutoSleep}
          onclick={() =>
            void deviceStore.updateSleep({
              auto_sleep_enabled: !deviceStore.snapshot.sleep.auto_sleep_enabled,
            })}
          class={`studio-btn-glass studio-focus-ring flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium ${
            !deviceStore.canControlAutoSleep
              ? 'cursor-not-allowed border-studio-border-soft bg-studio-panel/65 text-studio-disabled'
              : deviceStore.snapshot.sleep.auto_sleep_enabled
                ? 'border-accent-emerald/60 bg-accent-emerald/15 text-accent-emerald'
                : 'border-studio-border/80 bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
          }`}
        >
          <span class="inline-flex items-center gap-1.5 truncate">
            <MoonStar class="h-3.5 w-3.5 shrink-0" />
            <span class="truncate">{m.common.tray.autoSleep}</span>
          </span>
          <span class="shrink-0 font-mono text-[10px] tabular-nums">
            {#if !deviceStore.isOnline}
              --
            {:else}
              {deviceStore.snapshot.sleep.auto_sleep_enabled
                ? m.common.tray.minutesShort(sleepMinutes)
                : m.common.states.off}
            {/if}
          </span>
        </button>

        <button
          type="button"
          disabled={!deviceStore.canControlLedBlackout}
          aria-pressed={ledLit && deviceStore.canControlLedBlackout}
          onclick={() =>
            void deviceStore.updateLed({
              mode: 'stock',
              brightness: ledLit
                ? LED_DEFAULTS.BRIGHTNESS_MIN
                : LED_DEFAULTS.DEFAULT_BRIGHTNESS,
              custom_rgb_enabled: false,
            })}
          class={`studio-btn-glass studio-focus-ring flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium ${
            !deviceStore.canControlLedBlackout
              ? 'cursor-not-allowed border-studio-border-soft bg-studio-panel/65 text-studio-disabled'
              : ledLit
                ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
                : 'border-studio-border/80 bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
          }`}
        >
          <span class="inline-flex items-center gap-1.5 truncate">
            <Lightbulb class="h-3.5 w-3.5 shrink-0" />
            <span class="truncate">{m.common.tray.indicatorLed}</span>
          </span>
          <span class="shrink-0 font-mono text-[10px]">
            {#if !deviceStore.isOnline}
              --
            {:else}
              {ledLit ? m.common.states.on : m.common.tray.ledBlackout}
            {/if}
          </span>
        </button>

        <button
          type="button"
          disabled={!deviceStore.canControlBtGameMode}
          aria-pressed={deviceStore.snapshot.btGameMode && deviceStore.canControlBtGameMode}
          onclick={() => void deviceStore.toggleBtGameMode()}
          class={`studio-btn-glass studio-focus-ring flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium ${
            !deviceStore.canControlBtGameMode
              ? 'cursor-not-allowed border-studio-border-soft bg-studio-panel/65 text-studio-disabled'
              : deviceStore.snapshot.btGameMode
                ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
                : 'border-studio-border/80 bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
          }`}
        >
          <span class="inline-flex items-center gap-1.5 truncate">
            <Gamepad2 class="h-3.5 w-3.5 shrink-0" />
            <span class="truncate">{m.common.tray.btGame60ms}</span>
          </span>
          <span class="shrink-0 font-mono text-[10px]">
            {#if !deviceStore.isOnline}
              --
            {:else}
              {deviceStore.snapshot.btGameMode ? m.common.states.on : m.common.states.off}
            {/if}
          </span>
        </button>
      </section>

      <section>
        <div class="mb-1.5 text-[10.5px] font-medium text-studio-subtle">
          {m.common.tray.eqPresetTitle}
        </div>
        <LiquidGlassSegment
          items={trayEqItems}
          value={activeTrayEqPreset}
          role="radiogroup"
          ariaLabel={m.common.tray.eqPresetTitle}
          slotName="tray-eq-presets"
          accent="cyan"
          disabled={!deviceStore.canSwitchEqPreset}
          trackClass="gap-1 p-1"
          itemClass="flex items-center justify-center truncate rounded-lg px-2 py-1.5 text-center text-[11px] font-medium"
          onChange={(next) => void deviceStore.setEqPreset(next)}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={`truncate ${
                !deviceStore.canSwitchEqPreset
                  ? 'text-studio-disabled'
                  : active
                    ? 'text-accent-cyan'
                    : 'text-studio-muted'
              }`}
            >
              {m.common.eqPresets[entry.id].trayLabel}
            </span>
          {/snippet}
        </LiquidGlassSegment>
      </section>
    </div>

    <footer class="shrink-0 border-t border-studio-border-soft pt-2.5">
      <button
        type="button"
        onclick={() => void deviceStore.openMainWindow()}
        class="studio-btn-primary studio-focus-ring flex w-full items-center justify-center gap-2 rounded-xl bg-accent-amber px-3 py-2 text-xs font-semibold text-studio-on-accent"
      >
        <ExternalLink class="h-3.5 w-3.5" />
        <span>{m.common.tray.openMainConsole}</span>
      </button>
    </footer>
  </div>
</div>
