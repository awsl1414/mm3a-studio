<script lang="ts">
import {
  AlertCircle,
  ArrowLeftRight,
  ExternalLink,
  Gamepad2,
  GripHorizontal,
  Lightbulb,
  Loader2,
  MoonStar,
  Pin,
  PinOff,
  Plus,
  RefreshCw,
  Settings2,
  ShieldAlert,
  ShieldCheck,
  Volume2,
  VolumeX,
  WifiOff,
  X,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import BrandMark from './components/BrandMark.svelte';
import TrayFirstUseHint from './components/onboarding/TrayFirstUseHint.svelte';
import { LiquidGlassSegment, StudioSlider } from './components/ui';
import VolumeStepControls from './components/VolumeStepControls.svelte';
import {
  EQ_PRESETS,
  INPUT_SOURCE_MAP,
  INPUT_SOURCES,
  LED_DEFAULTS,
  resolveMasterVolumeMax,
  SLEEP_UI_LIMITS,
  volumeStepToDb,
} from './lib/constants';
import { formatCommandError } from './lib/i18n';
import {
  automationStore,
  deviceStore,
  i18nStore,
  mountStudioStores,
  onboardingStore,
  quickPeqStore,
  themeStore,
  unmountStudioStores,
} from './lib/stores';
import { isQuickPeqProfileActive, type QuickPeqProfile } from './lib/stores/quick-peq.svelte';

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
  if (automationStore.handleWindowKeydown(event, { isOtaLocked: deviceStore.isOtaLocked })) {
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
let stockFlashGuardShort = $derived(
  deviceStore.stockVolumeNoticeKind === 'usb'
    ? m.common.tray.flashGuardShortUsb
    : deviceStore.stockVolumeNoticeKind === 'bluetooth'
      ? m.common.tray.flashGuardShortBt
      : m.common.tray.flashGuardShort,
);
let displayedVolumeDb = $derived(
  volumeStepToDb(deviceStore.displayedVolume, deviceStore.snapshot.masterVolumeMax),
);
let displayedVolumePercent = $derived(
  Math.round(
    (deviceStore.displayedVolume / resolveMasterVolumeMax(deviceStore.snapshot.masterVolumeMax)) *
      100,
  ),
);
let formattedError = $derived(
  deviceStore.hardwareError
    ? formatCommandError(deviceStore.hardwareError, m, i18nStore.locale)
    : null,
);
let isConnecting = $derived(deviceStore.isConnecting);
let isScanning = $derived(isConnecting && deviceStore.connectionPhase === 'scanning');
let connectionDotClass = $derived(
  deviceStore.hardwareError
    ? 'bg-accent-rose'
    : deviceStore.snapshot.connected
      ? 'bg-accent-emerald'
      : isConnecting
        ? 'bg-accent-cyan animate-pulse'
        : 'bg-studio-subtle',
);
let connectionTooltip = $derived(
  formattedError ??
    (deviceStore.snapshot.connected
      ? m.common.connection.connected
      : isConnecting
        ? isScanning
          ? m.common.connection.scanning
          : m.common.connection.connecting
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
let trayQuickPeqRows = $derived(
  quickPeqStore.profiles.map((profile) => ({
    profile,
    active: isQuickPeqProfileActive(profile, {
      isOnline: deviceStore.isOnline,
      eqPreset: deviceStore.snapshot.eqPreset,
      activeProfileId: quickPeqStore.activeProfileId,
      hardwareBands: deviceStore.snapshot.peqBands,
      hardwarePreGainDb: deviceStore.snapshot.preGainDb,
    }),
    pending: quickPeqStore.applyingProfileId === profile.id,
  })),
);

async function applyQuickPeqProfile(profile: QuickPeqProfile): Promise<void> {
  if (deviceStore.isOtaLocked) return;
  await quickPeqStore.applyProfile(profile, () => {
    void deviceStore.focusMainWindowTab('eq_community');
  });
}
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="h-screen w-screen overflow-hidden bg-transparent">
  <div
    data-testid="tray-popover-card"
    class={`studio-tray-surface flex h-full w-full flex-col justify-between overflow-hidden px-3.5 py-3 text-studio-ink ${
      isLinux ? 'rounded-none' : 'rounded-[var(--studio-radius-sheet)]'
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
            {:else if isConnecting}
              {isScanning ? m.common.connection.scanning : m.common.connection.connecting}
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
          onclick={() => {
            themeStore.setPopoverPinned(!themeStore.popoverPinned);
            onboardingStore.markDesktopExtrasUsed();
            void onboardingStore.markTrayHintDismissed();
          }}
          title={themeStore.popoverPinned ? m.common.tray.pinTooltip : m.common.tray.unpinTooltip}
          aria-label={themeStore.popoverPinned
            ? m.common.tray.pinTooltip
            : m.common.tray.unpinTooltip}
          aria-pressed={themeStore.popoverPinned}
          class={`studio-btn-glass studio-focus-ring rounded-full border p-1.5 ${
            themeStore.popoverPinned
              ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
              : 'border-[var(--studio-card-border)] bg-studio-bg/85 text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink'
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
          class="studio-btn-glass studio-focus-ring rounded-full border border-[var(--studio-card-border)] bg-studio-bg/85 p-1.5 text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
        >
          <X class="h-3.5 w-3.5" />
        </button>
      </div>
    </header>

    {#if deviceStore.isOtaLocked}
      <div
        role="alert"
        data-testid="tray-ota-locked-banner"
        class="mt-2 flex shrink-0 items-start gap-1.5 rounded-[var(--studio-radius-control)] border border-accent-amber/55 bg-accent-amber/12 px-2.5 py-1.5 text-[11px] text-accent-amber"
      >
        <ShieldAlert class="mt-0.5 h-3.5 w-3.5 shrink-0" />
        <span class="break-words leading-snug">{m.errors.byReason.ota_in_progress_blocked}</span>
      </div>
    {/if}

    {#if deviceStore.hardwareError && formattedError}
      <div
        role="alert"
        class="mt-2 flex shrink-0 items-start justify-between gap-2 rounded-[var(--studio-radius-control)] border border-accent-rose/50 bg-accent-rose/12 px-2.5 py-1.5 text-[11px] text-studio-ink"
      >
        <div class="flex min-w-0 items-start gap-1.5">
          <AlertCircle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-rose" />
          <span class="break-words leading-snug">{formattedError}</span>
        </div>
        <button
          type="button"
          onclick={() => deviceStore.clearError()}
          aria-label={m.common.actions.closeErrorAriaLabel}
          class="studio-focus-ring shrink-0 rounded-full p-0.5 text-studio-subtle hover:text-studio-ink"
        >
          <X class="h-3 w-3" />
        </button>
      </div>
    {/if}

    <div class="min-h-0 flex-1 space-y-3 overflow-x-hidden overflow-y-auto py-3 pr-0.5">
      <TrayFirstUseHint />
      <section>
        <div class="mb-1.5 flex items-center justify-between gap-2 text-[10.5px] text-studio-subtle">
          <span class="shrink-0 font-medium">{m.common.tray.inputSwitchTitle}</span>
          {#if deviceStore.isOnline}
            <span
              data-testid="tray-input-status-badge"
              aria-busy={deviceStore.inputSwitchBusy}
              aria-live="polite"
              class={`inline-flex h-4 min-w-0 items-center gap-1 rounded-full px-1.5 font-medium whitespace-nowrap transition-colors duration-150 ${
                deviceStore.inputSwitchBusy
                  ? 'bg-accent-amber/12 text-accent-amber'
                  : 'font-mono text-studio-muted'
              }`}
            >
              {#if deviceStore.inputSwitchBusy}
                <span
                  class="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-accent-amber"
                  aria-hidden="true"
                ></span>
              {/if}
              <span class="truncate">
                {#if !deviceStore.canSwitchInput && !deviceStore.isOtaLocked}
                  {m.common.requiresTrack.v2Lite}
                {:else if deviceStore.inputSwitchBusy}
                  {m.console.inputMatrix.switchingBadge(
                    m.common.inputs[deviceStore.displayedInputSource].label,
                  )}
                {:else}
                  {m.common.inputs[deviceStore.displayedInputSource].label}
                {/if}
              </span>
            </span>
          {/if}
        </div>
        <LiquidGlassSegment
          items={trayInputItems}
          value={deviceStore.isOnline ? deviceStore.displayedInputSource : null}
          role="radiogroup"
          ariaLabel={m.common.tray.inputSwitchTitle}
          slotName="tray-input-matrix"
          accent="amber"
          disabled={!deviceStore.canSwitchInput}
          trackClass="gap-1 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
          itemClass="flex flex-col items-center justify-center gap-1 rounded-full py-1.5 text-center"
          onChange={(next) => void deviceStore.setInputSource(next)}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={`h-2 w-2 rounded-full ${
                entry.id === 'Usb' ? 'ring-1 ring-studio-muted/35' : 'ring-1 ring-studio-border/80'
              } ${INPUT_SOURCE_MAP[entry.id].ledDotClass}`}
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

      <section class="rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-panel/88 p-2.5">
        {#if !deviceStore.isOnline}
          <div class="space-y-2 text-[11px] text-studio-muted">
            <div class="flex items-start gap-2">
              {#if linuxUsbDenied && !isConnecting}
                <ShieldAlert class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber" />
                <span class="leading-relaxed text-studio-ink">{m.common.tray.linuxUsbDeniedHint}</span>
              {:else if isConnecting}
                <Loader2 class="mt-0.5 h-3.5 w-3.5 shrink-0 animate-spin text-accent-cyan" />
                <span class="leading-relaxed text-studio-ink">{m.common.tray.connectingHint}</span>
              {:else}
                <WifiOff class="mt-0.5 h-3.5 w-3.5 shrink-0 text-studio-subtle" />
                <span class="leading-relaxed">{m.common.tray.offlineHint}</span>
              {/if}
            </div>
            <div class="flex flex-wrap items-center gap-1.5">
              {#if linuxUsbDenied && !isConnecting}
                <button
                  type="button"
                  onclick={() => void deviceStore.focusMainWindowTab('settings')}
                  class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-2.5 py-1 text-[11px] font-semibold text-studio-on-accent"
                >
                  <ShieldCheck class="h-3 w-3" />
                  <span>{m.common.tray.authorizeUsbButton}</span>
                </button>
              {/if}
              <button
                type="button"
                disabled={deviceStore.retryingConnection || deviceStore.isOtaLocked}
                onclick={() => void deviceStore.refreshSnapshot()}
                class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated"
              >
                {#if deviceStore.retryingConnection}
                  <Loader2 class="h-3 w-3 animate-spin text-accent-cyan" />
                {:else}
                  <RefreshCw class="h-3 w-3 text-accent-cyan" />
                {/if}
                <span>{m.common.actions.retryConnect}</span>
              </button>
            </div>
          </div>
        {:else if deviceStore.showStockFlashGuard}
          <div class="flex items-center justify-between gap-2 text-[11px] text-accent-rose">
            <div class="flex min-w-0 items-start gap-1.5">
              <ShieldAlert class="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span class="leading-snug">{stockFlashGuardShort}</span>
            </div>
            <button
              type="button"
              onclick={() => void deviceStore.focusMainWindowTab('firmware')}
              class="studio-focus-ring shrink-0 rounded-full border border-accent-rose/35 bg-accent-rose/10 px-2 py-0.5 text-[10px] font-semibold text-accent-rose hover:bg-accent-rose/20"
            >
              {m.common.actions.upgradeNow}
            </button>
          </div>
        {:else if deviceStore.isV2LiteUacVolumeOnly}
          <div class="flex items-center justify-between gap-2 text-[11px] text-accent-cyan">
            <div class="flex min-w-0 items-start gap-1.5">
              <Volume2 class="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span class="leading-snug">{m.common.tray.v2LiteUacHint}</span>
            </div>
            <button
              type="button"
              onclick={() => void deviceStore.focusMainWindowTab('firmware')}
              class="studio-focus-ring shrink-0 rounded-full border border-accent-cyan/35 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-semibold text-accent-cyan hover:bg-accent-cyan/20"
            >
              {m.common.actions.upgradeNow}
            </button>
          </div>
        {:else}
          <div class="mb-2 flex items-center justify-between gap-1.5">
            <div class="flex min-w-0 items-center gap-1.5">
              <button
                type="button"
                data-testid="tray-mute-btn"
                disabled={!deviceStore.canControlMasterVolume}
                onclick={() => void deviceStore.toggleMute()}
                class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-full border px-2 py-1 text-[11px] font-medium ${
                  deviceStore.snapshot.muted
                    ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
                    : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-ink hover:bg-studio-elevated'
                }`}
              >
                {#if deviceStore.snapshot.muted}
                  <VolumeX class="h-3.5 w-3.5" />
                  <span>{m.common.tray.mutedLabel}</span>
                {:else}
                  <Volume2
                    class={`h-3.5 w-3.5 ${deviceStore.canControlMasterVolume ? 'text-accent-amber' : 'text-studio-disabled'}`}
                  />
                  <span>{m.common.tray.masterVolumeLabel}</span>
                {/if}
              </button>

              <button
                type="button"
                data-testid="tray-volume-mode-toggle"
                disabled={!deviceStore.canControlMasterVolume}
                title={m.common.tray.volumeModeToggleTooltip}
                aria-label={m.common.tray.volumeModeToggleTooltip}
                onclick={() =>
                  deviceStore.setVolumeControlMode(
                    deviceStore.volumeControlMode === 'absolute' ? 'relative' : 'absolute',
                  )}
                class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center rounded-full border border-[var(--studio-card-border)] bg-studio-bg/80 px-2 py-0.5 text-[10px] font-medium text-studio-muted hover:text-studio-ink"
              >
                {deviceStore.volumeControlMode === 'absolute'
                  ? m.common.tray.modeAbsoluteBadge
                  : m.common.tray.modeRelativeBadge}
              </button>
            </div>

            <div
              data-testid="tray-volume-readout"
              title={m.common.tray.volumeScaleReadoutTooltip}
              class="min-w-[6.75rem] shrink-0 whitespace-nowrap text-right font-mono text-xs tabular-nums"
            >
              <span class={`font-bold ${deviceStore.canControlMasterVolume ? 'text-studio-ink' : 'text-studio-disabled'}`}>
                {deviceStore.displayedVolume}/{deviceStore.snapshot.masterVolumeMax}
              </span>
              <span class={`ml-1 text-[10px] ${deviceStore.canControlMasterVolume ? 'text-accent-amber' : 'text-studio-disabled'}`}>
                {displayedVolumeDb.toFixed(1)} dB
              </span>
            </div>
          </div>

          {#if deviceStore.volumeControlMode === 'absolute'}
            <StudioSlider
              min={0}
              max={deviceStore.snapshot.masterVolumeMax}
              step={1}
              disabled={!deviceStore.canControlMasterVolume}
              value={deviceStore.displayedVolume}
              ariaLabel={m.common.tray.volumeSliderAriaLabel}
              accentColor="var(--color-accent-amber)"
              onpointerdown={() => deviceStore.beginVolumeDrag()}
              onpointerup={() => void deviceStore.endVolumeDrag()}
              onpointercancel={() => void deviceStore.endVolumeDrag(undefined, { cancelled: true })}
              oninput={(val) => deviceStore.previewMasterVolume(val)}
              onchange={(val) => void deviceStore.commitMasterVolume(val)}
            />
          {:else}
            <div
              role="progressbar"
              data-testid="tray-relative-volume-bar"
              aria-label={m.console.gainAndImage.relativeIndicatorAriaLabel}
              aria-valuemin={0}
              aria-valuemax={deviceStore.snapshot.masterVolumeMax}
              aria-valuenow={deviceStore.displayedVolume}
              class="relative h-2 w-full overflow-hidden rounded-full border-0 bg-studio-elevated"
            >
              <div
                class={`h-full rounded-full transition-[width] duration-150 ${
                  !deviceStore.canControlMasterVolume
                    ? 'bg-studio-border'
                    : deviceStore.snapshot.muted
                      ? 'bg-accent-rose/70'
                      : 'bg-accent-amber'
                }`}
                style:width={`${displayedVolumePercent}%`}
              ></div>
            </div>

            <div class="mt-2">
              <VolumeStepControls compact showMuteButton={false} />
            </div>
          {/if}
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
          class={`studio-btn-glass studio-focus-ring flex items-center justify-between rounded-[var(--studio-radius-inner)] border px-2.5 py-2 text-[11px] font-medium ${
            !deviceStore.canReverseLr
              ? 'cursor-not-allowed border-[var(--studio-card-border-soft)] bg-studio-panel/65 text-studio-disabled'
              : deviceStore.snapshot.lrReverse
                ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
                : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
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
          class={`studio-btn-glass studio-focus-ring flex items-center justify-between rounded-[var(--studio-radius-inner)] border px-2.5 py-2 text-[11px] font-medium ${
            !deviceStore.canControlAutoSleep
              ? 'cursor-not-allowed border-[var(--studio-card-border-soft)] bg-studio-panel/65 text-studio-disabled'
              : deviceStore.snapshot.sleep.auto_sleep_enabled
                ? 'border-accent-emerald/60 bg-accent-emerald/15 text-accent-emerald'
                : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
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
          onclick={() => void deviceStore.toggleLedBlackout(ledLit)}
          class={`studio-btn-glass studio-focus-ring flex items-center justify-between rounded-[var(--studio-radius-inner)] border px-2.5 py-2 text-[11px] font-medium ${
            !deviceStore.canControlLedBlackout
              ? 'cursor-not-allowed border-[var(--studio-card-border-soft)] bg-studio-panel/65 text-studio-disabled'
              : ledLit
                ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
                : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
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
          class={`studio-btn-glass studio-focus-ring flex items-center justify-between rounded-[var(--studio-radius-inner)] border px-2.5 py-2 text-[11px] font-medium ${
            !deviceStore.canControlBtGameMode
              ? 'cursor-not-allowed border-[var(--studio-card-border-soft)] bg-studio-panel/65 text-studio-disabled'
              : deviceStore.snapshot.btGameMode
                ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
                : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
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
        <div class="mb-1.5 flex items-center justify-between gap-2 text-[10.5px] font-medium text-studio-subtle">
          <span>{m.common.tray.eqPresetTitle}</span>
          {#if deviceStore.isOnline && deviceStore.snapshot.eqPreset === 'CustomPeq'}
            <span
              data-testid="tray-custom-peq-badge"
              class="rounded-full border border-accent-cyan/45 bg-accent-cyan/12 px-2 py-0.5 text-[10px] font-semibold text-accent-cyan"
            >
              {m.common.eqPresets.CustomPeq.trayLabel}
            </span>
          {/if}
        </div>
        <LiquidGlassSegment
          items={trayEqItems}
          value={activeTrayEqPreset}
          role="radiogroup"
          ariaLabel={m.common.tray.eqPresetTitle}
          slotName="tray-eq-presets"
          accent="cyan"
          disabled={!deviceStore.canSwitchEqPreset}
          trackClass="gap-1 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
          itemClass="flex items-center justify-center truncate rounded-full px-2 py-1.5 text-center text-[11px] font-medium"
          onChange={(next) => {
            quickPeqStore.setActiveProfileId(null);
            void deviceStore.setEqPreset(next);
          }}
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

        <div
          data-testid="tray-quick-peq-section"
          class="mt-2.5 border-t border-studio-border-soft pt-2.5"
        >
          <div class="mb-1.5 flex items-center justify-between gap-2 text-[10.5px]">
            <div class="flex min-w-0 items-center gap-1.5">
              <span class="truncate font-medium text-studio-subtle">
                {m.console.quickPeq.sectionTitle}
              </span>
              {#if quickPeqStore.count > 0}
                <span class="rounded-full bg-studio-panel px-1.5 py-0.5 font-mono text-[9.5px] text-studio-subtle tabular-nums">
                  {quickPeqStore.count}
                </span>
              {/if}
            </div>
            <button
              type="button"
              data-testid="tray-quick-peq-manage-btn"
              onclick={() => void deviceStore.focusMainWindowTab('console')}
              class="studio-btn-glass studio-focus-ring inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-2 py-0.5 text-[10px] font-medium text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
            >
              <Settings2 class="h-2.5 w-2.5" aria-hidden="true" />
              <span>{m.console.quickPeq.manageButton}</span>
            </button>
          </div>

          {#if trayQuickPeqRows.length === 0}
            <button
              type="button"
              data-testid="tray-quick-peq-empty-btn"
              onclick={() => void deviceStore.focusMainWindowTab('console')}
              class="studio-focus-ring flex w-full items-center justify-center gap-1.5 rounded-full border border-dashed border-[var(--studio-card-border)] bg-studio-panel/60 px-2.5 py-1.5 text-[10.5px] font-medium text-studio-muted transition-colors hover:border-accent-cyan/50 hover:text-accent-cyan"
            >
              <Plus class="h-3 w-3 shrink-0" aria-hidden="true" />
              <span class="truncate">{m.common.tray.quickPeqEmptyAction}</span>
            </button>
          {:else}
            <div class="grid grid-cols-2 gap-1.5">
              {#each trayQuickPeqRows as { profile, active, pending } (profile.id)}
                <button
                  type="button"
                  data-testid="tray-quick-peq-item"
                  disabled={pending || deviceStore.isOtaLocked}
                  aria-pressed={active}
                  title={deviceStore.canWritePeqHardware
                    ? m.console.quickPeq.applyTooltip(profile.name)
                    : m.common.tray.quickPeqOpenWorkbenchTooltip(profile.name)}
                  onclick={() => void applyQuickPeqProfile(profile)}
                  class={`studio-btn-glass studio-focus-ring flex min-w-0 items-center gap-1.5 rounded-full border px-2.5 py-1.5 text-left text-[11px] font-medium transition-colors ${
                    active
                      ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
                      : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated/70'
                  }`}
                >
                  <span
                    class={`h-1.5 w-1.5 shrink-0 rounded-full ${
                      active ? 'bg-accent-cyan' : 'bg-studio-border'
                    }`}
                    aria-hidden="true"
                  ></span>
                  <span class="truncate">{profile.name}</span>
                </button>
              {/each}
            </div>
            {#if !deviceStore.canWritePeqHardware}
              <p
                data-testid="tray-quick-peq-offline-hint"
                class="mt-1.5 text-[10px] leading-snug text-studio-subtle"
              >
                {m.common.tray.quickPeqOfflineHint}
              </p>
            {/if}
          {/if}
        </div>
      </section>
    </div>

    <footer class="shrink-0 border-t border-studio-border-soft pt-2.5">
      <button
        type="button"
        onclick={() => void deviceStore.openMainWindow()}
        class="studio-btn-primary studio-focus-ring flex w-full items-center justify-center gap-2 rounded-full bg-accent-amber px-3 py-2 text-xs font-semibold text-studio-on-accent"
      >
        <ExternalLink class="h-3.5 w-3.5" />
        <span>{m.common.tray.openMainConsole}</span>
      </button>
    </footer>
  </div>
</div>
