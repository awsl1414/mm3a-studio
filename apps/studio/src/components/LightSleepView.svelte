<script lang="ts">
import {
  BellOff,
  Bluetooth,
  Lightbulb,
  MoonStar,
  Palette,
  Power,
  ShieldAlert,
  Sparkles,
} from '@lucide/svelte';
import { hexToRgb, INPUT_SOURCES, LED_DEFAULTS, rgbToHex, SLEEP_UI_LIMITS } from '../lib/constants';
import { deviceStore, i18nStore } from '../lib/stores';
import StudioSwitch from './StudioSwitch.svelte';

let lastNonZeroBrightness = $state<number>(LED_DEFAULTS.DEFAULT_BRIGHTNESS);
let showMultipointModal = $state(false);
let multipointAckRisk = $state(false);
let multipointDisableLdac = $state(false);

function handleMultipointToggle(nextEnabled: boolean): void {
  if (!nextEnabled) {
    void deviceStore.setMultipointLabs(false, true, false);
    return;
  }
  multipointAckRisk = false;
  multipointDisableLdac = false;
  showMultipointModal = true;
}

function closeMultipointModal(): void {
  showMultipointModal = false;
  multipointAckRisk = false;
  multipointDisableLdac = false;
}

async function confirmEnableMultipointLabs(): Promise<void> {
  if (!multipointAckRisk || !multipointDisableLdac) return;
  const ok = await deviceStore.setMultipointLabs(true, true, true);
  if (ok) {
    closeMultipointModal();
  }
}

let m = $derived(i18nStore.m);
let ledBlackout = $derived(deviceStore.displayedLedBrightness === LED_DEFAULTS.BRIGHTNESS_MIN);
let currentRgbHex = $derived(
  rgbToHex(deviceStore.snapshot.led.r, deviceStore.snapshot.led.g, deviceStore.snapshot.led.b),
);
let sleepTimeoutMinutes = $derived(
  deviceStore.snapshot.sleep.timeout_sec === 0
    ? SLEEP_UI_LIMITS.STOCK_DEFAULT_MINUTES
    : Math.max(
        1,
        Math.round(deviceStore.snapshot.sleep.timeout_sec / SLEEP_UI_LIMITS.SECONDS_PER_MINUTE),
      ),
);

function handleBlackoutToggle(blackout: boolean): void {
  if (blackout) {
    if (deviceStore.snapshot.led.brightness > LED_DEFAULTS.BRIGHTNESS_MIN) {
      lastNonZeroBrightness = deviceStore.snapshot.led.brightness;
    }
    void deviceStore.updateLed({
      brightness: LED_DEFAULTS.BRIGHTNESS_MIN,
      custom_rgb_enabled: false,
    });
  } else {
    const restore = deviceStore.canControlLedRgb
      ? Math.max(LED_DEFAULTS.MIN_RESTORE_BRIGHTNESS, lastNonZeroBrightness)
      : LED_DEFAULTS.BRIGHTNESS_MAX;
    void deviceStore.updateLed({ brightness: restore });
  }
}

function handleBrightnessInput(event: Event): void {
  const brightness = Number((event.currentTarget as HTMLInputElement).value);
  if (brightness > LED_DEFAULTS.BRIGHTNESS_MIN) lastNonZeroBrightness = brightness;
  deviceStore.previewLedBrightness(brightness);
}

function handleBrightnessCommit(event: Event): void {
  const brightness = Number((event.currentTarget as HTMLInputElement).value);
  if (brightness > LED_DEFAULTS.BRIGHTNESS_MIN) lastNonZeroBrightness = brightness;
  void deviceStore.updateLed({ brightness });
}

function selectCustomHex(hex: string): void {
  const [r, g, b] = hexToRgb(hex);
  const brightness =
    deviceStore.snapshot.led.brightness === LED_DEFAULTS.BRIGHTNESS_MIN
      ? lastNonZeroBrightness
      : deviceStore.snapshot.led.brightness;
  void deviceStore.updateLed({
    custom_rgb_enabled: true,
    brightness,
    r,
    g,
    b,
    persist: true,
  });
}

function handleColorPick(event: Event): void {
  selectCustomHex((event.currentTarget as HTMLInputElement).value);
}

function handleSleepTimeoutCommit(event: Event): void {
  const minutes = Number((event.currentTarget as HTMLInputElement).value);
  void deviceStore.updateSleep({ timeout_sec: minutes * SLEEP_UI_LIMITS.SECONDS_PER_MINUTE });
}
</script>

<div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-4">
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Lightbulb class="h-4 w-4 text-accent-amber" />
        <div>
          <h2 class="text-sm font-semibold text-studio-ink">{m.lightSleep.led.title}</h2>
          <p class="text-xs text-studio-muted">{m.lightSleep.led.subtitle}</p>
        </div>
      </div>

      <div
        class="h-7 w-7 rounded-full border border-studio-border transition-all"
        style={`background:${deviceStore.effectiveLedHex}; box-shadow: ${
          ledBlackout ? 'none' : `0 0 12px ${deviceStore.effectiveLedHex}`
        };`}
        title={m.lightSleep.led.previewTooltip}
      ></div>
    </div>

    <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3.5">
      <div class="flex items-center justify-between">
        <div>
          <p class="text-xs font-medium text-studio-ink">{m.lightSleep.led.blackoutTitle}</p>
          <p class="text-[11px] text-studio-muted">{m.lightSleep.led.blackoutDesc}</p>
        </div>
        <StudioSwitch
          checked={ledBlackout}
          label={m.lightSleep.led.blackoutAriaLabel}
          onChange={handleBlackoutToggle}
        />
      </div>

      <div class="border-t border-studio-border-soft pt-3">
        <div class="mb-1.5 flex items-center justify-between text-xs">
          <span class="flex items-center gap-1.5 text-studio-muted">
            {m.lightSleep.led.dimmingLabel}
            {#if !deviceStore.canControlLedRgb}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          </span>
          <span class="font-mono text-studio-ink tabular-nums">
            {deviceStore.displayedLedBrightness} / {LED_DEFAULTS.BRIGHTNESS_MAX}
          </span>
        </div>
        <input
          type="range"
          min={LED_DEFAULTS.BRIGHTNESS_MIN}
          max={LED_DEFAULTS.BRIGHTNESS_MAX}
          step="1"
          disabled={!deviceStore.canControlLedRgb}
          value={deviceStore.displayedLedBrightness}
          oninput={handleBrightnessInput}
          onchange={handleBrightnessCommit}
          aria-label={m.lightSleep.led.brightnessAriaLabel}
          class="studio-fader w-full disabled:opacity-40"
        />
      </div>

      <div class="border-t border-studio-border-soft pt-3 space-y-2.5">
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-1.5 text-xs text-studio-ink">
            <Palette class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{m.lightSleep.led.followInputTitle}</span>
          </div>
          <StudioSwitch
            checked={!deviceStore.snapshot.led.custom_rgb_enabled}
            disabled={!deviceStore.canControlLedRgb}
            label={m.lightSleep.led.followInputAriaLabel}
            onChange={(follow) => void deviceStore.updateLed({ custom_rgb_enabled: !follow })}
          />
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            {#each LED_DEFAULTS.SWATCHES as hex (hex)}
              <button
                type="button"
                disabled={!deviceStore.canControlLedRgb}
                onclick={() => selectCustomHex(hex)}
                aria-label={m.lightSleep.led.selectColorAriaLabel(hex)}
                class={`h-6 w-6 rounded-full border-2 transition-transform hover:scale-110 disabled:opacity-40 ${
                  deviceStore.snapshot.led.custom_rgb_enabled && currentRgbHex === hex
                    ? 'border-studio-ink scale-110'
                    : 'border-studio-border'
                }`}
                style={`background:${hex};`}
              ></button>
            {/each}
          </div>

          <label class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-xs text-studio-muted">
            <span>{m.lightSleep.led.rgbLabel}</span>
            <input
              type="color"
              disabled={!deviceStore.canControlLedRgb}
              value={currentRgbHex}
              onchange={handleColorPick}
              class="h-4 w-5 cursor-pointer bg-transparent disabled:opacity-40"
            />
          </label>
        </div>
      </div>
    </div>
  </section>

  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-4">
    <div class="flex items-center gap-2">
      <MoonStar class="h-4 w-4 text-accent-cyan" />
      <div>
        <div class="flex items-center gap-2">
          <h2 class="text-sm font-semibold text-studio-ink">{m.lightSleep.sleepAndLabs.title}</h2>
          {#if !deviceStore.canControlAutoSleep}
            <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
              {m.common.requiresTrack.v2Full}
            </span>
          {/if}
        </div>
        <p class="text-xs text-studio-muted">{m.lightSleep.sleepAndLabs.subtitle}</p>
      </div>
    </div>

    <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3.5">
      <div class="flex items-center justify-between">
        <div>
          <p class="text-xs font-medium text-studio-ink">{m.lightSleep.sleepAndLabs.autoSleepTitle}</p>
          <p class="text-[11px] text-studio-muted">{m.lightSleep.sleepAndLabs.autoSleepDesc}</p>
        </div>
        <StudioSwitch
          checked={deviceStore.snapshot.sleep.auto_sleep_enabled}
          disabled={!deviceStore.canControlAutoSleep}
          label={m.lightSleep.sleepAndLabs.autoSleepAriaLabel}
          onChange={(checked) => void deviceStore.updateSleep({ auto_sleep_enabled: checked })}
        />
      </div>

      <div>
        <div class="mb-1.5 flex items-center justify-between text-xs">
          <span class="text-studio-muted">{m.lightSleep.sleepAndLabs.sleepDurationLabel}</span>
          <span class="font-mono text-accent-cyan tabular-nums">
            {deviceStore.snapshot.sleep.auto_sleep_enabled
              ? m.lightSleep.sleepAndLabs.sleepDurationValue(
                  sleepTimeoutMinutes,
                  deviceStore.snapshot.sleep.timeout_sec,
                )
              : m.lightSleep.sleepAndLabs.sleepDisabledValue}
          </span>
        </div>
        <input
          type="range"
          min={SLEEP_UI_LIMITS.SLIDER_MIN_MINUTES}
          max={SLEEP_UI_LIMITS.SLIDER_MAX_MINUTES}
          step={SLEEP_UI_LIMITS.SLIDER_STEP_MINUTES}
          disabled={!deviceStore.snapshot.sleep.auto_sleep_enabled || !deviceStore.canControlAutoSleep}
          value={sleepTimeoutMinutes}
          onchange={handleSleepTimeoutCommit}
          aria-label={m.lightSleep.sleepAndLabs.sleepDurationAriaLabel}
          class="studio-fader w-full disabled:opacity-40"
        />
      </div>
    </div>

    <div class="space-y-2.5">
      <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5">
        <div class="flex items-center gap-2.5">
          <BellOff class="h-4 w-4 text-accent-amber" />
          <div>
            <p class="text-xs font-medium text-studio-ink">{m.lightSleep.sleepAndLabs.promptToneTitle}</p>
            <p class="text-[11px] text-studio-muted">{m.lightSleep.sleepAndLabs.promptToneDesc}</p>
          </div>
        </div>
        <StudioSwitch
          checked={deviceStore.snapshot.promptToneMuted}
          label={m.lightSleep.sleepAndLabs.promptToneAriaLabel}
          onChange={() => void deviceStore.togglePromptToneMuted()}
        />
      </div>

      <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-3">
        <div class="mb-2 flex items-center justify-between gap-2 text-xs font-medium text-studio-ink">
          <span class="flex items-center gap-2">
            <Power class="h-3.5 w-3.5 text-accent-emerald" />
            <span>{m.lightSleep.sleepAndLabs.bootDefaultTitle}</span>
          </span>
          {#if !deviceStore.canControlBootConfig}
            <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
              {m.common.requiresTrack.v2Full}
            </span>
          {/if}
        </div>
        <div class="flex flex-wrap gap-1.5">
          <button
            type="button"
            disabled={!deviceStore.canControlBootConfig}
            onclick={() => void deviceStore.setBootDefaultInput(null)}
            class={`rounded-lg border px-2.5 py-1 text-xs transition-colors disabled:opacity-40 ${
              deviceStore.snapshot.bootConfig.boot_default_source === null
                ? 'border-accent-emerald/60 bg-accent-emerald/15 text-accent-emerald'
                : 'border-studio-border bg-studio-bg text-studio-muted hover:text-studio-ink'
            }`}
          >
            {m.lightSleep.sleepAndLabs.followLastShutdown}
          </button>
          {#each INPUT_SOURCES as source (source.id)}
            <button
              type="button"
              disabled={!deviceStore.canControlBootConfig}
              onclick={() => void deviceStore.setBootDefaultInput(source.id)}
              class={`rounded-lg border px-2.5 py-1 text-xs transition-colors disabled:opacity-40 ${
                deviceStore.snapshot.bootConfig.boot_default_source === source.id
                  ? 'border-accent-emerald/60 bg-accent-emerald/15 text-accent-emerald'
                  : 'border-studio-border bg-studio-bg text-studio-muted hover:text-studio-ink'
              }`}
            >
              {m.common.inputs[source.id].label}
            </button>
          {/each}
        </div>
      </div>

      <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
        <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3 py-2.5">
          <div class="flex items-center gap-2">
            <Bluetooth class="h-4 w-4 text-led-bt" />
            <div>
              <p class="text-xs font-medium text-studio-ink">{m.lightSleep.sleepAndLabs.ldacTitle}</p>
              <p class="text-[10px] text-studio-muted">{m.lightSleep.sleepAndLabs.ldacDesc}</p>
            </div>
          </div>
          <StudioSwitch
            checked={deviceStore.snapshot.ldacEnabled}
            label={m.lightSleep.sleepAndLabs.ldacAriaLabel}
            onChange={() => void deviceStore.toggleLdac()}
          />
        </div>

        <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3 py-2.5">
          <div class="flex items-center gap-2">
            <Sparkles class="h-4 w-4 text-accent-cyan" />
            <div>
              <div class="flex items-center gap-1.5">
                <p class="text-xs font-medium text-studio-ink">{m.lightSleep.sleepAndLabs.multipointTitle}</p>
                {#if !deviceStore.canUseBtAdvanced}
                  <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1 py-0.2 text-[9px] text-accent-amber">
                    {m.common.requiresTrack.v2Full}
                  </span>
                {/if}
              </div>
              <p class="text-[10px] text-studio-muted">
                {deviceStore.snapshot.multipointEnabled
                  ? m.lightSleep.sleepAndLabs.multipointActiveBadge
                  : m.lightSleep.sleepAndLabs.multipointDesc}
              </p>
            </div>
          </div>
          <StudioSwitch
            checked={deviceStore.snapshot.multipointEnabled}
            disabled={!deviceStore.canUseBtAdvanced}
            label={m.lightSleep.sleepAndLabs.multipointAriaLabel}
            onChange={handleMultipointToggle}
          />
        </div>
      </div>
    </div>
  </section>
</div>

{#if showMultipointModal}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm"
    role="dialog"
    aria-modal="true"
    aria-labelledby="multipoint-labs-modal-title"
  >
    <div class="w-full max-w-md space-y-4 rounded-2xl border border-accent-amber/55 bg-studio-panel p-5 shadow-2xl">
      <div class="flex items-start gap-3">
        <ShieldAlert class="mt-0.5 h-5 w-5 shrink-0 text-accent-amber" />
        <div class="space-y-1.5">
          <h3 id="multipoint-labs-modal-title" class="text-sm font-bold text-studio-ink">
            {m.lightSleep.sleepAndLabs.multipointModalTitle}
          </h3>
          <p class="text-xs leading-relaxed text-studio-muted">
            {m.lightSleep.sleepAndLabs.multipointModalBody}
          </p>
        </div>
      </div>

      <div class="space-y-2">
        <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-studio-border bg-studio-surface p-3 text-xs text-studio-ink">
          <input
            type="checkbox"
            checked={multipointAckRisk}
            onchange={(e) => (multipointAckRisk = (e.currentTarget as HTMLInputElement).checked)}
            class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
          />
          <span>{m.lightSleep.sleepAndLabs.multipointAckRiskLabel}</span>
        </label>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-studio-border bg-studio-surface p-3 text-xs text-studio-ink">
          <input
            type="checkbox"
            checked={multipointDisableLdac}
            onchange={(e) =>
              (multipointDisableLdac = (e.currentTarget as HTMLInputElement).checked)}
            class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
          />
          <span>{m.lightSleep.sleepAndLabs.multipointDisableLdacLabel}</span>
        </label>
      </div>

      <div class="flex items-center justify-end gap-2">
        <button
          type="button"
          onclick={closeMultipointModal}
          class="rounded-xl border border-studio-border bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          {m.lightSleep.sleepAndLabs.multipointCancel}
        </button>
        <button
          type="button"
          disabled={!multipointAckRisk || !multipointDisableLdac}
          onclick={() => void confirmEnableMultipointLabs()}
          class="rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
        >
          {m.lightSleep.sleepAndLabs.multipointConfirmEnable}
        </button>
      </div>
    </div>
  </div>
{/if}
