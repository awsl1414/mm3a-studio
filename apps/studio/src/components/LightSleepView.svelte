<script lang="ts">
import {
  AlertCircle,
  BellOff,
  Bluetooth,
  Gamepad2,
  Lightbulb,
  MoonStar,
  Palette,
  Power,
  ShieldAlert,
  Sparkles,
  Timer,
  Trash2,
  Volume2,
} from '@lucide/svelte';
import {
  hexToRgb,
  INPUT_SOURCES,
  isHighLuminanceHex,
  LED_DEFAULTS,
  OFF_TIMER_PRESET_MINUTES,
  rgbToHex,
  SLEEP_UI_LIMITS,
} from '../lib/constants';
import { formatCommandError } from '../lib/i18n';
import { deviceStore, themeStore } from '../lib/stores';
import type { InputSource, LedMode } from '../lib/types';
import { createActiveGate, useViewActive, useViewI18n } from '../lib/view-active-context';
import DangerPowerOffModal from './DangerPowerOffModal.svelte';
import PersistencePolicyControl from './PersistencePolicyControl.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import {
  AppModal,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  SettingRow,
  StudioSlider,
} from './ui';

const LED_MODE_ITEMS: ReadonlyArray<{ id: LedMode }> = [
  { id: 'stock' },
  { id: 'custom_rgb' },
  { id: 'vu_rhythm' },
];
const OFF_TIMER_ITEMS = OFF_TIMER_PRESET_MINUTES.map((minutes) => ({
  id: String(minutes),
  minutes,
}));
type BootDefaultOptionId = 'follow_last' | InputSource;
const BOOT_DEFAULT_ITEMS: ReadonlyArray<{ id: BootDefaultOptionId }> = [
  { id: 'follow_last' },
  ...INPUT_SOURCES.map((source) => ({ id: source.id })),
];

let showMultipointModal = $state(false);
let multipointAckRisk = $state(false);
let multipointDisableLdac = $state(false);
let multipointSubmitting = $state(false);
let multipointModalError = $state<string | null>(null);
let showClearPdlModal = $state(false);
let clearPdlSubmitting = $state(false);
let showBtResetModal = $state(false);
let draftRgbHex = $state<string | null>(null);
let draftSleepMinutes = $state<number | null>(null);
let pendingOffTimerEnabled = $state<boolean | null>(null);

function handleMultipointToggle(nextEnabled: boolean): void {
  if (!deviceStore.canUseBtAdvanced) return;
  if (!nextEnabled) {
    void deviceStore.setMultipointLabs(false, true, false);
    return;
  }
  multipointAckRisk = false;
  multipointDisableLdac = false;
  multipointModalError = null;
  showMultipointModal = true;
}
function handleMultipointOpenChange(open: boolean): void {
  if (multipointSubmitting) return;
  showMultipointModal = open;
  if (!open) {
    multipointAckRisk = false;
    multipointDisableLdac = false;
    multipointModalError = null;
  }
}
async function confirmEnableMultipointLabs(): Promise<void> {
  if (!multipointAckRisk || !multipointDisableLdac || multipointSubmitting) return;
  multipointSubmitting = true;
  multipointModalError = null;
  try {
    if (await deviceStore.setMultipointLabs(true, true, true)) handleMultipointOpenChange(false);
    else if (deviceStore.lastError)
      multipointModalError = formatCommandError(deviceStore.lastError, m, viewI18n.locale);
  } finally {
    multipointSubmitting = false;
  }
}
const isViewActive = useViewActive();
const gate = createActiveGate(isViewActive);
const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let lightState = $derived.by(
  gate(() => {
    const snap = deviceStore.snapshot;
    const ledBlackout = deviceStore.displayedLedBrightness === LED_DEFAULTS.BRIGHTNESS_MIN;
    const committedRgbHex = rgbToHex(snap.led.r, snap.led.g, snap.led.b);
    const committedSleepMinutes =
      snap.sleep.timeout_sec === 0
        ? SLEEP_UI_LIMITS.STOCK_DEFAULT_MINUTES
        : Math.max(1, Math.round(snap.sleep.timeout_sec / SLEEP_UI_LIMITS.SECONDS_PER_MINUTE));
    const displayedRgbHex = draftRgbHex ?? committedRgbHex;
    const previewLedDotHex = ledBlackout
      ? 'var(--color-studio-elevated)'
      : (draftRgbHex ?? deviceStore.effectiveLedHex);
    const isLightScheme = themeStore.resolvedScheme === 'light';
    const isHighLumLedInLight =
      isLightScheme && !ledBlackout && isHighLuminanceHex(previewLedDotHex);
    return {
      isMobileFormFactor: deviceStore.extendedPlatform.formFactor === 'mobile',
      isLightScheme,
      isOnline: deviceStore.isOnline,
      canControlLedBlackout: deviceStore.canControlLedBlackout,
      canControlLedRgb: deviceStore.canControlLedRgb,
      canTogglePromptTone: deviceStore.canTogglePromptTone,
      canControlBootConfig: deviceStore.canControlBootConfig,
      canControlAutoSleep: deviceStore.canControlAutoSleep,
      canControlOffTimer: deviceStore.canControlOffTimer,
      canControlBtGameMode: deviceStore.canControlBtGameMode,
      canToggleLdac: deviceStore.canToggleLdac,
      canUseBtAdvanced: deviceStore.canUseBtAdvanced,
      displayedLedBrightness: deviceStore.displayedLedBrightness,
      displayedLedPercent: Math.round(
        (deviceStore.displayedLedBrightness / LED_DEFAULTS.BRIGHTNESS_MAX) * 100,
      ),
      ledBlackout,
      committedRgbHex,
      displayedRgbHex,
      previewLedDotHex,
      isHighLumLedInLight,
      ledSliderAccentColor: ledBlackout
        ? 'var(--color-accent-amber)'
        : isHighLumLedInLight
          ? 'var(--color-accent-cyan)'
          : previewLedDotHex,
      ledMode: snap.led.mode,
      promptToneMuted: snap.promptToneMuted,
      bootDefaultSource: (snap.bootConfig.boot_default_source ??
        'follow_last') as BootDefaultOptionId,
      usbKeepaliveEnabled: deviceStore.usbKeepaliveEnabled,
      autoSleepEnabled: snap.sleep.auto_sleep_enabled,
      isStockDefaultSleep: snap.sleep.timeout_sec === 0 && draftSleepMinutes === null,
      displayedSleepMinutes: draftSleepMinutes ?? committedSleepMinutes,
      displayedSleepSeconds:
        draftSleepMinutes !== null
          ? draftSleepMinutes * SLEEP_UI_LIMITS.SECONDS_PER_MINUTE
          : snap.sleep.timeout_sec === 0
            ? SLEEP_UI_LIMITS.STOCK_DEFAULT_SEC
            : snap.sleep.timeout_sec,
      offTimerEnabled: pendingOffTimerEnabled ?? snap.sleep.off_timer_enabled,
      offTimerMinutes: snap.sleep.off_timer_minutes,
      btGameMode: snap.btGameMode,
      ldacEnabled: snap.ldacEnabled,
      multipointEnabled: snap.multipointEnabled,
    };
  }),
);

const handleBlackoutToggle = (blackout: boolean) => void deviceStore.toggleLedBlackout(blackout);
const handleBrightnessChange = (brightness: number, commit: boolean) =>
  commit
    ? void deviceStore.commitLedBrightness(brightness)
    : deviceStore.previewLedBrightness(brightness);
async function selectCustomHex(hex: string): Promise<boolean> {
  const [r, g, b] = hexToRgb(hex);
  const { brightness: cur, mode } = deviceStore.snapshot.led;
  const targetMode: LedMode = mode === 'vu_rhythm' ? 'vu_rhythm' : 'custom_rgb';
  return deviceStore.updateLed({
    mode: targetMode,
    custom_rgb_enabled: targetMode === 'custom_rgb',
    brightness: cur === LED_DEFAULTS.BRIGHTNESS_MIN ? LED_DEFAULTS.DEFAULT_BRIGHTNESS : cur,
    r,
    g,
    b,
  });
}
async function handleColorCommit(event: Event): Promise<void> {
  const input = event.currentTarget as HTMLInputElement;
  draftRgbHex = input.value;
  const ok = await selectCustomHex(input.value);
  draftRgbHex = null;
  if (!ok) input.value = lightState.committedRgbHex;
}
async function handleSleepTimeoutCommit(minutes: number): Promise<void> {
  draftSleepMinutes = minutes;
  await deviceStore.updateSleep({ timeout_sec: minutes * SLEEP_UI_LIMITS.SECONDS_PER_MINUTE });
  draftSleepMinutes = null;
}
async function handleOffTimerToggle(checked: boolean): Promise<void> {
  pendingOffTimerEnabled = checked;
  try {
    await deviceStore.updateOffTimer(
      checked,
      checked ? Math.max(15, deviceStore.snapshot.sleep.off_timer_minutes || 30) : 0,
    );
  } finally {
    pendingOffTimerEnabled = null;
  }
}
async function confirmClearBtPdl(): Promise<void> {
  if (clearPdlSubmitting) return;
  clearPdlSubmitting = true;
  try {
    if (await deviceStore.btClearPdl()) showClearPdlModal = false;
  } finally {
    clearPdlSubmitting = false;
  }
}
</script>

<PageContainer>
  <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
    <!-- 左列：面板指示灯 + 声音与启动 -->
    <div class="space-y-4">
      <SectionCard headingLevel="h2" title={m.lightSleep.led.title} class="space-y-4">
        {#snippet icon()}
          <Lightbulb class="mt-0.5 h-4 w-4 text-accent-amber" />
        {/snippet}

        {#snippet titleBadge()}
          {#if lightState.canControlLedBlackout}
            <PersistencePolicyControl
              switchId="led_state"
              disabled={!lightState.canControlLedBlackout}
            />
          {/if}
        {/snippet}

        {#snippet headerRight()}
          <div class="flex items-center gap-2">
            {#if lightState.ledMode !== 'stock'}
              <span class="font-mono text-[11px] uppercase text-studio-subtle tabular-nums">
                {lightState.displayedRgbHex}
              </span>
            {:else}
              <span class="text-[11px] text-studio-subtle">
                {m.lightSleep.led.modeStock}
              </span>
            {/if}
            <div
              class={`h-6 w-6 shrink-0 rounded-full border transition-[background-color,box-shadow,border-color] duration-150 ${
                lightState.isHighLumLedInLight
                  ? 'border-studio-muted/55 ring-1 ring-studio-border'
                  : 'border-studio-border'
              }`}
              style={`background:${lightState.previewLedDotHex}; box-shadow: ${
                lightState.ledBlackout
                  ? 'none'
                  : lightState.isHighLumLedInLight
                    ? '0 0 0 1px color-mix(in oklab, var(--color-studio-muted) 25%, transparent)'
                    : `0 0 10px ${lightState.previewLedDotHex}`
              };`}
              title={m.lightSleep.led.previewTooltip}
            ></div>
          </div>
        {/snippet}

        <div class="space-y-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5">
          <SettingRow
            surface="plain"
            title={m.lightSleep.led.blackoutTitle}
            description={m.lightSleep.led.blackoutDesc}
          >
            {#snippet badge()}
              {#if lightState.isOnline && !lightState.canControlLedBlackout}
                <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
                  {m.common.requiresTrack.v2Full}
                </span>
              {/if}
            {/snippet}
            {#snippet control()}
              <StudioSwitch
                checked={lightState.ledBlackout}
                disabled={!lightState.canControlLedBlackout}
                label={m.lightSleep.led.blackoutAriaLabel}
                onChange={handleBlackoutToggle}
              />
            {/snippet}
          </SettingRow>

          <div class="border-t border-studio-border-soft pt-3">
            <div class="mb-1.5 flex items-center justify-between text-xs">
              <span class="flex items-center gap-1.5 text-studio-muted">
                {m.lightSleep.led.dimmingLabel}
                {#if lightState.isOnline && !lightState.canControlLedRgb}
                  <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
                    {m.common.requiresTrack.v2Full}
                  </span>
                {/if}
              </span>
              <span class="flex items-baseline gap-1.5 font-mono tabular-nums">
                <span class="font-semibold text-studio-ink">{lightState.displayedLedPercent}%</span>
                <span class="text-[10.5px] text-studio-subtle">
                  {lightState.displayedLedBrightness}/{LED_DEFAULTS.BRIGHTNESS_MAX}
                </span>
              </span>
            </div>
            <StudioSlider
              min={LED_DEFAULTS.BRIGHTNESS_MIN}
              max={LED_DEFAULTS.BRIGHTNESS_MAX}
              step={1}
              disabled={!lightState.canControlLedRgb}
              value={lightState.displayedLedBrightness}
              ariaLabel={m.lightSleep.led.brightnessAriaLabel}
              accentColor={lightState.ledSliderAccentColor}
              onpointerdown={() => deviceStore.beginLedBrightnessDrag()}
              onpointerup={() => void deviceStore.endLedBrightnessDrag()}
              onpointercancel={() => void deviceStore.endLedBrightnessDrag()}
              oninput={(v) => handleBrightnessChange(v, false)}
              onchange={(v) => handleBrightnessChange(v, true)}
            />
          </div>

          <div class="space-y-2.5 border-t border-studio-border-soft pt-3">
            <div class="flex items-center justify-between gap-2 text-xs">
              <span class="inline-flex items-center gap-1.5 font-medium text-studio-ink">
                <Palette class="h-3.5 w-3.5 text-accent-cyan" />
                <span>{m.lightSleep.led.modeLabel}</span>
              </span>
            </div>

            <LiquidGlassSegment
              items={LED_MODE_ITEMS}
              value={lightState.ledMode}
              role="radiogroup"
              ariaLabel={m.lightSleep.led.modeAriaLabel}
              slotName="led-mode-segment"
              accent="cyan"
              disabled={!lightState.canControlLedRgb}
              trackClass="gap-1 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
              itemClass={lightState.isMobileFormFactor
                ? 'flex min-h-[44px] items-center justify-center rounded-full px-2 py-2 text-center text-xs font-medium'
                : 'flex items-center justify-center rounded-full px-2 py-1.5 text-center text-xs font-medium'}
              onChange={(next) => {
                if (deviceStore.canControlLedRgb) {
                  void deviceStore.updateLed({ mode: next, custom_rgb_enabled: next === 'custom_rgb' });
                }
              }}
            >
              {#snippet item({ item: opt, active })}
                <span
                  class={!lightState.canControlLedRgb
                    ? 'text-studio-disabled'
                    : active
                      ? 'text-accent-cyan'
                      : 'text-studio-muted'}
                >
                  {opt.id === 'stock'
                    ? m.lightSleep.led.modeStock
                    : opt.id === 'custom_rgb'
                      ? m.lightSleep.led.modeCustomRgb
                      : m.lightSleep.led.modeMusicRhythm}
                </span>
              {/snippet}
            </LiquidGlassSegment>

            {#if lightState.ledMode === 'vu_rhythm'}
              <p class="text-[11px] text-studio-muted">{m.lightSleep.led.musicRhythmHint}</p>
            {/if}

            <div class="grid grid-cols-4 place-items-center gap-2 sm:flex sm:flex-wrap sm:items-center sm:justify-between">
              <div class="contents sm:flex sm:flex-wrap sm:items-center sm:gap-2">
                {#each LED_DEFAULTS.SWATCHES as hex (hex)}
                  <button
                    type="button"
                    disabled={!lightState.canControlLedRgb}
                    onclick={() => void selectCustomHex(hex)}
                    aria-label={m.lightSleep.led.selectColorAriaLabel(hex)}
                    class={`studio-focus-ring rounded-full border-2 transition-transform hover:scale-110 disabled:cursor-not-allowed ${
                      lightState.isMobileFormFactor ? 'h-10 w-10' : 'h-6 w-6'
                    } ${
                      (lightState.ledMode === 'custom_rgb' || lightState.ledMode === 'vu_rhythm') &&
                      lightState.displayedRgbHex === hex
                        ? 'scale-110 border-studio-ink'
                        : lightState.isLightScheme && isHighLuminanceHex(hex)
                          ? 'border-studio-muted/55'
                          : 'border-studio-border'
                    }`}
                    style={`background:${hex};`}
                  ></button>
                {/each}
              </div>

              <label
                class={`inline-flex items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-2.5 text-xs text-studio-muted sm:px-3 ${
                  lightState.isMobileFormFactor ? 'min-h-[40px] py-1.5' : 'py-1'
                }`}
              >
                <span>{m.lightSleep.led.rgbLabel}</span>
                <input
                  type="color"
                  disabled={!lightState.canControlLedRgb}
                  value={lightState.displayedRgbHex}
                  oninput={(e) => (draftRgbHex = (e.currentTarget as HTMLInputElement).value)}
                  onchange={handleColorCommit}
                  class="h-4 w-5 cursor-pointer bg-transparent disabled:cursor-not-allowed"
                />
              </label>
            </div>
          </div>
        </div>
      </SectionCard>

      <SectionCard
        headingLevel="h2"
        title={m.lightSleep.sleepAndLabs.soundAndBootTitle}
        class="space-y-3"
      >
        {#snippet icon()}
          <Volume2 class="mt-0.5 h-4 w-4 text-accent-emerald" />
        {/snippet}

        <SettingRow
          title={m.lightSleep.sleepAndLabs.promptToneTitle}
          description={m.lightSleep.sleepAndLabs.promptToneDesc}
        >
          {#snippet icon()}
            <BellOff class="h-4 w-4 text-accent-amber" />
          {/snippet}
          {#snippet badge()}
            <PersistencePolicyControl
              switchId="prompt_tone_muted"
              disabled={!lightState.canTogglePromptTone}
            />
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={lightState.promptToneMuted}
              disabled={!lightState.canTogglePromptTone}
              label={m.lightSleep.sleepAndLabs.promptToneAriaLabel}
              onChange={() => void deviceStore.togglePromptToneMuted()}
            />
          {/snippet}
        </SettingRow>

        <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3">
          <div class="mb-2 flex flex-wrap items-center justify-between gap-2 text-xs font-medium text-studio-ink">
            <span class="flex flex-wrap items-center gap-2">
              <Power class="h-3.5 w-3.5 text-accent-emerald" />
              <span>{m.lightSleep.sleepAndLabs.bootDefaultTitle}</span>
              <PersistencePolicyControl
                switchId="boot_default_input"
                disabled={!lightState.canControlBootConfig}
              />
            </span>
            {#if lightState.isOnline && !lightState.canControlBootConfig}
              <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          </div>
          <LiquidGlassSegment
            items={BOOT_DEFAULT_ITEMS}
            value={lightState.bootDefaultSource}
            layout="wrap"
            role="radiogroup"
            ariaLabel={m.lightSleep.sleepAndLabs.bootDefaultTitle}
            slotName="boot-default-input"
            accent="emerald"
            disabled={!lightState.canControlBootConfig}
            trackClass="w-full gap-0.5 p-1"
            itemClass="flex flex-auto items-center justify-center whitespace-nowrap rounded-[var(--studio-radius-control)] px-2 py-1 text-[11px] font-medium"
            onChange={(next) =>
              void deviceStore.setBootDefaultInput(next === 'follow_last' ? null : next)}
          >
            {#snippet item({ item: entry, active })}
              <span
                class={!lightState.canControlBootConfig
                  ? 'text-studio-disabled'
                  : active
                    ? 'text-accent-emerald'
                    : 'text-studio-muted'}
              >
                {entry.id === 'follow_last'
                  ? m.lightSleep.sleepAndLabs.followLastShutdown
                  : m.common.inputs[entry.id].label}
              </span>
            {/snippet}
          </LiquidGlassSegment>
        </div>

        <SettingRow
          title={m.lightSleep.sleepAndLabs.usbKeepBleTitle}
          description={m.lightSleep.sleepAndLabs.usbKeepBleDesc}
        >
          {#snippet icon()}
            <Bluetooth class="h-4 w-4 text-accent-cyan" />
          {/snippet}
          {#snippet badge()}
            {#if lightState.isOnline && !lightState.canControlBootConfig}
              <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[9px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={lightState.usbKeepaliveEnabled}
              disabled={!lightState.canControlBootConfig}
              label={m.lightSleep.sleepAndLabs.usbKeepBleAriaLabel}
              onChange={(checked) => void deviceStore.setUsbKeepalive(checked)}
            />
          {/snippet}
        </SettingRow>
      </SectionCard>
    </div>

    <!-- 右列：电源与休眠 + 统一蓝牙与无线 -->
    <div class="space-y-4">
      <SectionCard headingLevel="h2" title={m.lightSleep.sleepAndLabs.title} class="space-y-3.5">
        {#snippet icon()}
          <MoonStar class="mt-0.5 h-4 w-4 text-accent-cyan" />
        {/snippet}

        {#snippet titleBadge()}
          {#if lightState.isOnline && !lightState.canControlAutoSleep}
            <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
              {m.common.requiresTrack.v2Full}
            </span>
          {/if}
        {/snippet}

        <div class="space-y-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5">
          <SettingRow
            surface="plain"
            title={m.lightSleep.sleepAndLabs.autoSleepTitle}
            infoTip={m.lightSleep.sleepAndLabs.autoSleepDesc}
          >
            {#snippet badge()}
              <PersistencePolicyControl
                switchId="auto_sleep"
                disabled={!lightState.canControlAutoSleep}
              />
            {/snippet}
            {#snippet control()}
              <StudioSwitch
                checked={lightState.autoSleepEnabled}
                disabled={!lightState.canControlAutoSleep}
                label={m.lightSleep.sleepAndLabs.autoSleepAriaLabel}
                onChange={(checked) => void deviceStore.updateSleep({ auto_sleep_enabled: checked })}
              />
            {/snippet}
          </SettingRow>

          <div>
            <div class="mb-1.5 flex items-center justify-between text-xs">
              <span class="text-studio-muted">{m.lightSleep.sleepAndLabs.sleepDurationLabel}</span>
              <span class="font-mono text-accent-cyan tabular-nums">
                {lightState.autoSleepEnabled
                  ? lightState.isStockDefaultSleep
                    ? m.lightSleep.sleepAndLabs.sleepStockDefaultValue(
                        lightState.displayedSleepMinutes,
                      )
                    : m.lightSleep.sleepAndLabs.sleepDurationValue(
                        lightState.displayedSleepMinutes,
                        lightState.displayedSleepSeconds,
                      )
                  : m.lightSleep.sleepAndLabs.sleepDisabledValue}
              </span>
            </div>
            <StudioSlider
              min={SLEEP_UI_LIMITS.SLIDER_MIN_MINUTES}
              max={SLEEP_UI_LIMITS.SLIDER_MAX_MINUTES}
              step={SLEEP_UI_LIMITS.SLIDER_STEP_MINUTES}
              disabled={!lightState.autoSleepEnabled || !lightState.canControlAutoSleep}
              value={lightState.displayedSleepMinutes}
              ariaLabel={m.lightSleep.sleepAndLabs.sleepDurationAriaLabel}
              accentColor="var(--color-accent-cyan)"
              oninput={(minutes) => (draftSleepMinutes = minutes)}
              onchange={(val) => void handleSleepTimeoutCommit(val)}
            />
          </div>

          <div class="space-y-2 border-t border-studio-border-soft pt-3">
            <SettingRow
              surface="plain"
              title={m.lightSleep.sleepAndLabs.offTimerTitle}
              infoTip={lightState.isOnline && !lightState.canControlOffTimer
                ? m.lightSleep.sleepAndLabs.offTimerPureBleDisabledHint
                : m.lightSleep.sleepAndLabs.offTimerDesc}
            >
              {#snippet icon()}
                <Timer class="h-3.5 w-3.5 text-accent-cyan" />
              {/snippet}
              {#snippet badge()}
                {#if lightState.isOnline && !lightState.canControlOffTimer}
                  <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
                    {m.lightSleep.sleepAndLabs.offTimerUsbOnlyBadge}
                  </span>
                {/if}
              {/snippet}
              {#snippet control()}
                <StudioSwitch
                  checked={lightState.offTimerEnabled}
                  disabled={!lightState.canControlOffTimer}
                  label={m.lightSleep.sleepAndLabs.offTimerAriaLabel}
                  onChange={(checked) => void handleOffTimerToggle(checked)}
                />
              {/snippet}
            </SettingRow>
            <LiquidGlassSegment
              items={OFF_TIMER_ITEMS}
              value={lightState.offTimerEnabled ? String(lightState.offTimerMinutes) : null}
              layout="equal"
              role="radiogroup"
              ariaLabel={m.lightSleep.sleepAndLabs.offTimerTitle}
              slotName="off-timer-presets"
              accent="cyan"
              disabled={!lightState.canControlOffTimer}
              trackClass="gap-1 p-1"
              itemClass={lightState.isMobileFormFactor
                ? 'flex min-h-[44px] items-center justify-center rounded-[var(--studio-radius-control)] px-2.5 py-2 font-mono text-[11px] tabular-nums'
                : 'flex items-center justify-center rounded-[var(--studio-radius-control)] px-2.5 py-1 font-mono text-[11px] tabular-nums'}
              onChange={(next) => void deviceStore.updateOffTimer(true, Number(next))}
            >
              {#snippet item({ item: entry, active })}
                <span
                  class={!lightState.canControlOffTimer
                    ? 'text-studio-disabled'
                    : active
                      ? 'text-accent-cyan'
                      : 'text-studio-muted'}
                >
                  {m.lightSleep.sleepAndLabs.offTimerMinutesLabel(Number(entry.id))}
                </span>
              {/snippet}
            </LiquidGlassSegment>
          </div>
        </div>
      </SectionCard>

      <SectionCard
        headingLevel="h2"
        title={m.lightSleep.sleepAndLabs.wirelessTitle}
        testId="device-wireless-card"
        class="space-y-2.5"
      >
        {#snippet icon()}
          <Bluetooth class="mt-0.5 h-4 w-4 text-led-bt" />
        {/snippet}

        <SettingRow
          title={m.lightSleep.sleepAndLabs.btGameTitle}
          description={m.lightSleep.sleepAndLabs.btGameDesc}
          infoTip={m.lightSleep.sleepAndLabs.btGameInfoTip}
        >
          {#snippet icon()}
            <Gamepad2 class="h-4 w-4 text-accent-cyan" />
          {/snippet}
          {#snippet badge()}
            {#if lightState.isOnline && !lightState.canControlBtGameMode}
              <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[9px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={lightState.btGameMode}
              disabled={!lightState.canControlBtGameMode}
              label={m.lightSleep.sleepAndLabs.btGameAriaLabel}
              onChange={() => void deviceStore.toggleBtGameMode()}
            />
          {/snippet}
        </SettingRow>

        <SettingRow
          title={m.lightSleep.sleepAndLabs.ldacTitle}
          description={lightState.multipointEnabled
            ? m.lightSleep.sleepAndLabs.ldacMultipointDisabledHint
            : m.lightSleep.sleepAndLabs.ldacDesc}
        >
          {#snippet icon()}
            <Bluetooth class="h-4 w-4 text-led-bt" />
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={lightState.ldacEnabled}
              disabled={!lightState.canToggleLdac}
              label={m.lightSleep.sleepAndLabs.ldacAriaLabel}
              onChange={() => void deviceStore.toggleLdac()}
            />
          {/snippet}
        </SettingRow>

        <SettingRow
          title={m.lightSleep.sleepAndLabs.multipointTitle}
          description={lightState.multipointEnabled
            ? m.lightSleep.sleepAndLabs.multipointActiveBadge
            : m.lightSleep.sleepAndLabs.multipointDesc}
        >
          {#snippet icon()}
            <Sparkles class="h-4 w-4 text-accent-cyan" />
          {/snippet}
          {#snippet badge()}
            <span class="rounded-full border border-accent-cyan/35 bg-accent-cyan/10 px-1.5 py-0.5 text-[9px] font-medium text-accent-cyan">
              {m.lightSleep.sleepAndLabs.multipointLabsBadge}
            </span>
            {#if lightState.isOnline && !lightState.canUseBtAdvanced}
              <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[9px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={lightState.multipointEnabled}
              disabled={!lightState.canUseBtAdvanced}
              label={m.lightSleep.sleepAndLabs.multipointAriaLabel}
              onChange={handleMultipointToggle}
            />
          {/snippet}
        </SettingRow>

        <div class="space-y-2 border-t border-studio-border-soft pt-3">
          <div class="flex items-center justify-between text-xs font-medium text-studio-muted">
            <span>{m.lightSleep.sleepAndLabs.btMaintenanceLabel}</span>
            {#if lightState.isOnline && !lightState.canUseBtAdvanced}
              <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          </div>

          <div class="grid grid-cols-2 items-center gap-2 sm:flex sm:flex-wrap">
            <button
              type="button"
              data-testid="device-bt-pairing-btn"
              disabled={!lightState.canUseBtAdvanced}
              onclick={() => void deviceStore.btEnterPairing()}
              class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated sm:flex-1"
            >
              <Bluetooth class="h-3.5 w-3.5 shrink-0 text-led-bt" />
              <span>{m.lightSleep.sleepAndLabs.btEnterPairingButton}</span>
            </button>

            <button
              type="button"
              data-testid="device-bt-clear-pdl-btn"
              disabled={!lightState.canUseBtAdvanced}
              onclick={() => {
                if (deviceStore.canUseBtAdvanced) showClearPdlModal = true;
              }}
              class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated sm:flex-1"
            >
              <Trash2 class="h-3.5 w-3.5 shrink-0 text-studio-muted" />
              <span>{m.lightSleep.sleepAndLabs.btClearPdlButton}</span>
            </button>

            <button
              type="button"
              data-testid="device-bt-reset-poweroff-btn"
              disabled={!lightState.canUseBtAdvanced}
              onclick={() => {
                if (deviceStore.canUseBtAdvanced) showBtResetModal = true;
              }}
              class="studio-btn-danger studio-focus-ring studio-disabled-surface col-span-2 inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-full border border-accent-rose/45 bg-accent-rose/10 px-3 py-1.5 text-xs font-medium text-accent-rose hover:bg-accent-rose/20 sm:col-span-1 sm:flex-1"
            >
              <Power class="h-3.5 w-3.5 shrink-0" />
              <span>{m.lightSleep.sleepAndLabs.btResetPowerOffButton}</span>
            </button>
          </div>
        </div>
      </SectionCard>
    </div>
  </div>
</PageContainer>

<AppModal
  open={showMultipointModal}
  onOpenChange={handleMultipointOpenChange}
  title={m.lightSleep.sleepAndLabs.multipointModalTitle}
  subtitle={m.lightSleep.sleepAndLabs.multipointModalBody}
  tone="default"
  closeDisabled={multipointSubmitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-amber" />
  {/snippet}

  <div class="space-y-2">
    <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3 text-xs text-studio-ink">
      <input
        type="checkbox"
        disabled={multipointSubmitting}
        checked={multipointAckRisk}
        onchange={(e) => (multipointAckRisk = (e.currentTarget as HTMLInputElement).checked)}
        class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
      />
      <span>{m.lightSleep.sleepAndLabs.multipointAckRiskLabel}</span>
    </label>

    <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3 text-xs text-studio-ink">
      <input
        type="checkbox"
        disabled={multipointSubmitting}
        checked={multipointDisableLdac}
        onchange={(e) =>
          (multipointDisableLdac = (e.currentTarget as HTMLInputElement).checked)}
        class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
      />
      <span>{m.lightSleep.sleepAndLabs.multipointDisableLdacLabel}</span>
    </label>
  </div>

  {#if multipointModalError}
    <div
      role="alert"
      class="flex items-start gap-2 rounded-[var(--studio-radius-inner)] border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-accent-rose"
    >
      <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
      <span>{multipointModalError}</span>
    </div>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      disabled={multipointSubmitting}
      onclick={() => handleMultipointOpenChange(false)}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      disabled={!multipointAckRisk || !multipointDisableLdac || multipointSubmitting}
      onclick={() => void confirmEnableMultipointLabs()}
      class="studio-btn-primary studio-focus-ring studio-disabled-accent rounded-full border border-transparent bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
    >
      {m.lightSleep.sleepAndLabs.multipointConfirmEnable}
    </button>
  {/snippet}
</AppModal>

<AppModal
  open={showClearPdlModal}
  onOpenChange={(next) => {
    if (!clearPdlSubmitting) showClearPdlModal = next;
  }}
  title={m.lightSleep.sleepAndLabs.btClearPdlModalTitle}
  subtitle={m.lightSleep.sleepAndLabs.btClearPdlModalBody}
  tone="danger"
  closeDisabled={clearPdlSubmitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-rose" />
  {/snippet}

  <p class="rounded-[var(--studio-radius-inner)] border border-accent-rose/35 bg-accent-rose/8 px-3 py-2 text-xs leading-relaxed text-studio-ink">
    {m.lightSleep.sleepAndLabs.btClearPdlModalHint}
  </p>

  {#snippet footer()}
    <button
      type="button"
      disabled={clearPdlSubmitting}
      onclick={() => (showClearPdlModal = false)}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      data-testid="device-bt-clear-pdl-confirm-btn"
      disabled={clearPdlSubmitting}
      onclick={() => void confirmClearBtPdl()}
      class="studio-btn-danger studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-[#e11d48] px-4 py-1.5 text-xs font-semibold text-white hover:bg-[#be123c]"
    >
      <Trash2 class="h-3.5 w-3.5" />
      <span>{m.lightSleep.sleepAndLabs.btClearPdlConfirmAction}</span>
    </button>
  {/snippet}
</AppModal>

<DangerPowerOffModal
  open={showBtResetModal}
  onOpenChange={(next) => (showBtResetModal = next)}
/>
