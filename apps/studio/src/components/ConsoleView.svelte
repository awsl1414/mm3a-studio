<script lang="ts">
import {
  ArrowLeftRight,
  AudioLines,
  Bluetooth,
  Gamepad2,
  PowerOff,
  ShieldAlert,
  SlidersHorizontal,
  Trash2,
  Volume2,
  VolumeX,
  Waves,
} from '@lucide/svelte';
import {
  EQ_PRESETS,
  INPUT_SOURCES,
  LR_BALANCE_LIMITS,
  PEQ_LIMITS,
  volumeStepToDb,
} from '../lib/constants';
import { deviceStore, i18nStore } from '../lib/stores';
import AcousticAssistantSlot from './AcousticAssistantSlot.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import VuMeter from './VuMeter.svelte';

let showPowerOffConfirmModal = $state(false);
let powerOffRiskChecked = $state(false);

function openPowerOffConfirm(): void {
  powerOffRiskChecked = false;
  showPowerOffConfirmModal = true;
}

function closePowerOffConfirm(): void {
  showPowerOffConfirmModal = false;
  powerOffRiskChecked = false;
}

async function confirmClearBtAndPowerOff(): Promise<void> {
  if (!powerOffRiskChecked) return;
  await deviceStore.clearBtPairAndPowerOff(true);
  closePowerOffConfirm();
}

function handleVolumeInput(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  deviceStore.previewMasterVolume(Number(target.value));
}

function handleVolumeCommit(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  void deviceStore.commitMasterVolume(Number(target.value));
}

function handleBalanceInput(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  deviceStore.previewLrBalance(Number(target.value));
}

function handleBalanceCommit(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  void deviceStore.setLrBalance(Number(target.value));
}

let m = $derived(i18nStore.m);
let activeInputCopy = $derived(m.common.inputs[deviceStore.snapshot.inputSource]);
let inputSourceItems = $derived(
  INPUT_SOURCES.map((source) => ({
    ...source,
    ...m.common.inputs[source.id],
  })),
);
let displayedVolumeDb = $derived(volumeStepToDb(deviceStore.displayedVolume));
let displayedVolumePercent = $derived(
  Math.round(
    (deviceStore.displayedVolume / Math.max(1, deviceStore.snapshot.masterVolumeMax)) * 100,
  ),
);
</script>

<div class="space-y-4">
  <div class="md:hidden">
    <AcousticAssistantSlot />
  </div>

  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div>
        <div class="flex items-center gap-2">
          <h2 class="text-sm font-semibold text-studio-ink">{m.console.inputMatrix.title}</h2>
          {#if !deviceStore.canSwitchInput}
            <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] font-medium text-accent-amber">
              {m.common.requiresTrack.v2Lite}
            </span>
          {/if}
        </div>
        <p class="text-xs text-studio-muted">{m.console.inputMatrix.subtitle}</p>
      </div>
      <span class="rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1 font-mono text-xs text-studio-muted">
        {m.console.inputMatrix.currentBadge(deviceStore.activeInputMeta.shortLabel, activeInputCopy.ledName)}
      </span>
    </div>

    <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-3 lg:grid-cols-5">
      {#each inputSourceItems as source (source.id)}
        <button
          type="button"
          disabled={!deviceStore.canSwitchInput}
          onclick={() => void deviceStore.setInputSource(source.id)}
          class={`group flex min-h-11 flex-col items-start rounded-xl border p-3 text-left transition-all disabled:cursor-not-allowed disabled:opacity-50 ${
            deviceStore.snapshot.inputSource === source.id
              ? 'border-accent-amber/70 bg-accent-amber/10'
              : 'border-studio-border bg-studio-surface hover:border-studio-muted/50 hover:bg-studio-elevated/60'
          }`}
        >
          <div class="mb-2 flex w-full items-center justify-between">
            <span class={`h-2.5 w-2.5 rounded-full ${source.ledDotClass}`}></span>
            <span class="font-mono text-[10px] text-studio-subtle">{source.ledName}</span>
          </div>
          <span class="text-sm font-semibold text-studio-ink">{source.label}</span>
          <span class="mt-0.5 text-[11px] leading-snug text-studio-muted line-clamp-1">
            {source.description}
          </span>
        </button>
      {/each}
    </div>
  </section>

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 lg:col-span-7">
      <div class="mb-4 flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Volume2 class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">{m.console.gainAndImage.title}</h3>
        </div>
        <button
          type="button"
          disabled={deviceStore.flashWearOnPreGain}
          onclick={() => void deviceStore.toggleMute()}
          class={`inline-flex min-h-9 items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${
            deviceStore.snapshot.muted
              ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
              : 'border-studio-border bg-studio-surface text-studio-ink hover:bg-studio-elevated'
          }`}
        >
          {#if deviceStore.snapshot.muted}
            <VolumeX class="h-3.5 w-3.5" />
            <span>{m.console.gainAndImage.mutedAction}</span>
          {:else}
            <Volume2 class="h-3.5 w-3.5" />
            <span>{m.console.gainAndImage.muteAction}</span>
          {/if}
        </button>
      </div>

      {#if deviceStore.flashWearOnPreGain}
        <div
          role="alert"
          class="mb-4 rounded-xl border border-accent-rose/50 bg-accent-rose/10 p-3.5 text-xs"
        >
          <div class="flex items-start justify-between gap-3">
            <div class="flex items-start gap-2.5">
              <ShieldAlert class="mt-0.5 h-4 w-4 shrink-0 text-accent-rose" />
              <div class="space-y-1">
                <p class="font-semibold text-studio-ink">
                  {m.console.gainAndImage.flashGuardTitle}
                </p>
                <p class="leading-relaxed text-studio-muted">
                  {m.console.gainAndImage.flashGuardBody}
                </p>
              </div>
            </div>
            <button
              type="button"
              onclick={() => (deviceStore.activeSection = 'firmware')}
              class="shrink-0 rounded-lg bg-accent-amber px-2.5 py-1.5 text-[11px] font-semibold text-studio-on-accent hover:opacity-90"
            >
              {m.console.gainAndImage.upgradeToV2Lite}
            </button>
          </div>
        </div>
      {/if}

      <div class="mb-5 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4">
        <div class="mb-2 flex items-baseline justify-between">
          <span class="text-xs text-studio-muted">
            {m.console.gainAndImage.masterVolumeLabel(PEQ_LIMITS.MASTER_VOL_MAX)}
          </span>
          <div class="flex items-baseline gap-2 font-mono tabular-nums">
            <span class="text-2xl font-bold text-studio-ink">
              {#if deviceStore.flashWearOnPreGain}
                {m.common.states.locked}
              {:else if deviceStore.snapshot.muted}
                {m.common.states.mute}
              {:else}
                {displayedVolumePercent}%
              {/if}
            </span>
            <span class="text-xs text-accent-amber">
              {deviceStore.displayedVolume}/{deviceStore.snapshot.masterVolumeMax} · {displayedVolumeDb.toFixed(1)} dB
            </span>
          </div>
        </div>
        <input
          type="range"
          min="0"
          max={PEQ_LIMITS.MASTER_VOL_MAX}
          step="1"
          disabled={deviceStore.flashWearOnPreGain}
          value={deviceStore.displayedVolume}
          oninput={handleVolumeInput}
          onchange={handleVolumeCommit}
          aria-label={m.console.gainAndImage.masterVolumeAriaLabel}
          class="studio-fader w-full disabled:opacity-35"
        />
        <div class="mt-1.5 flex justify-between font-mono text-[10px] text-studio-subtle tabular-nums">
          <span>-45.0 dB (0)</span>
          <span>-33.8 dB (4)</span>
          <span>-22.5 dB (8)</span>
          <span>-11.3 dB (12)</span>
          <span>0.0 dB (16)</span>
        </div>
      </div>

      <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4">
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <SlidersHorizontal class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-medium text-studio-ink">{m.console.gainAndImage.lrBalanceLabel}</span>
            {#if !deviceStore.canControlBalanceAndMono}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          </div>
          <div class="flex items-center gap-2 font-mono text-xs tabular-nums">
            <span class="text-accent-cyan">
              {deviceStore.displayedBalanceDb === 0
                ? m.console.gainAndImage.lrBalanceCenter
                : `${deviceStore.displayedBalanceDb > 0 ? 'R +' : 'L '}${deviceStore.displayedBalanceDb.toFixed(2)} dB`}
            </span>
            {#if deviceStore.displayedBalanceDb !== 0 && deviceStore.canControlBalanceAndMono}
              <button
                type="button"
                onclick={() => void deviceStore.setLrBalance(0)}
                class="rounded border border-studio-border px-1.5 py-0.5 text-[10px] text-studio-muted hover:text-studio-ink"
              >
                {m.console.gainAndImage.lrBalanceReset}
              </button>
            {/if}
          </div>
        </div>

        <input
          type="range"
          min={LR_BALANCE_LIMITS.MIN_DB}
          max={LR_BALANCE_LIMITS.MAX_DB}
          step={LR_BALANCE_LIMITS.STEP_DB}
          disabled={!deviceStore.canControlBalanceAndMono}
          value={deviceStore.displayedBalanceDb}
          oninput={handleBalanceInput}
          onchange={handleBalanceCommit}
          aria-label={m.console.gainAndImage.lrBalanceAriaLabel}
          class="studio-fader w-full disabled:opacity-40"
        />

        <div class="flex items-center justify-between border-t border-studio-border-soft pt-3">
          <div>
            <p class="text-xs font-medium text-studio-ink">{m.console.gainAndImage.monoDownmixTitle}</p>
            <p class="text-[11px] text-studio-muted">{m.console.gainAndImage.monoDownmixDesc}</p>
          </div>
          <StudioSwitch
            checked={deviceStore.snapshot.monoDownmix}
            disabled={!deviceStore.canControlBalanceAndMono}
            label={m.console.gainAndImage.monoDownmixAriaLabel}
            onChange={() => void deviceStore.toggleMonoDownmix()}
          />
        </div>
      </div>
    </section>

    <section class="flex flex-col justify-between gap-4 rounded-2xl border border-studio-border bg-studio-panel p-4 lg:col-span-5">
      <div class="space-y-3">
        <div class="flex items-center gap-2">
          <AudioLines class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">{m.console.quickToggles.title}</h3>
        </div>

        <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-3">
          <div class="flex items-center gap-2.5">
            <ArrowLeftRight class="h-4 w-4 text-accent-cyan" />
            <div>
              <p class="text-xs font-medium text-studio-ink">{m.console.quickToggles.lrSwapTitle}</p>
              <p class="text-[11px] text-studio-muted">
                {deviceStore.capabilities.supports_hid_lr_reverse
                  ? m.console.quickToggles.lrSwapDescHid
                  : m.console.quickToggles.lrSwapDescBle}
              </p>
            </div>
          </div>
          <StudioSwitch
            checked={deviceStore.snapshot.lrReverse}
            disabled={!deviceStore.canReverseLr}
            label={m.console.quickToggles.lrSwapAriaLabel}
            onChange={() => void deviceStore.toggleLrReverse()}
          />
        </div>

        <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-3">
          <div class="flex items-center gap-2.5">
            <Gamepad2 class="h-4 w-4 text-accent-amber" />
            <div>
              <p class="text-xs font-medium text-studio-ink">{m.console.quickToggles.btGameTitle}</p>
              <p class="text-[11px] text-studio-muted">{m.console.quickToggles.btGameDesc}</p>
            </div>
          </div>
          <StudioSwitch
            checked={deviceStore.snapshot.btGameMode}
            label={m.console.quickToggles.btGameAriaLabel}
            onChange={() => void deviceStore.toggleBtGameMode()}
          />
        </div>
      </div>

      <div class="rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3.5">
        <div class="mb-2.5 flex items-center justify-between">
          <div class="flex items-center gap-1.5">
            <Waves class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-semibold text-studio-ink">{m.console.quickToggles.quickEqTitle}</span>
          </div>
          <button
            type="button"
            onclick={() => (deviceStore.activeSection = 'eq_community')}
            class="text-[11px] text-accent-amber hover:underline"
          >
            {m.console.quickToggles.openPeqLink}
          </button>
        </div>

        <div class="flex flex-wrap gap-1.5">
          {#each EQ_PRESETS as preset (preset.id)}
            <button
              type="button"
              onclick={() => void deviceStore.setEqPreset(preset.id)}
              class={`rounded-lg border px-2.5 py-1.5 text-xs font-medium transition-colors ${
                deviceStore.snapshot.eqPreset === preset.id
                  ? 'border-accent-cyan/70 bg-accent-cyan/15 text-accent-cyan'
                  : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
              }`}
            >
              {m.common.eqPresets[preset.id].label}
            </button>
          {/each}
        </div>
      </div>
    </section>
  </div>

  <VuMeter />

  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Bluetooth class="h-4 w-4 text-led-bt" />
        <div>
          <div class="flex items-center gap-2">
            <h3 class="text-sm font-semibold text-studio-ink">{m.console.btControls.title}</h3>
            {#if !deviceStore.canUseBtAdvanced}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          </div>
          <p class="text-xs text-studio-muted">{m.console.btControls.subtitle}</p>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={!deviceStore.canUseBtAdvanced}
          onclick={() => void deviceStore.btEnterPairing()}
          class="inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated disabled:cursor-not-allowed disabled:opacity-45"
        >
          <Bluetooth class="h-3.5 w-3.5 text-led-bt" />
          <span>{m.console.btControls.enterPairingButton}</span>
        </button>

        <button
          type="button"
          disabled={!deviceStore.canUseBtAdvanced}
          onclick={() => void deviceStore.btClearPdl()}
          class="inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink disabled:cursor-not-allowed disabled:opacity-45"
        >
          <Trash2 class="h-3.5 w-3.5 text-accent-amber" />
          <span>{m.console.btControls.clearPdlButton}</span>
        </button>

        <button
          type="button"
          onclick={openPowerOffConfirm}
          class="inline-flex items-center gap-1.5 rounded-xl border border-accent-rose/55 bg-accent-rose/12 px-3 py-1.5 text-xs font-semibold text-accent-rose hover:bg-accent-rose/20"
        >
          <PowerOff class="h-3.5 w-3.5" />
          <span>{m.console.btControls.dangerPowerOffButton}</span>
          <span class="rounded bg-accent-rose/20 px-1.5 py-0.2 font-mono text-[10px]">
            {m.console.btControls.dangerBadge}
          </span>
        </button>
      </div>
    </div>
  </section>
</div>

{#if showPowerOffConfirmModal}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm"
    role="dialog"
    aria-modal="true"
    aria-labelledby="hid-05-danger-title"
  >
    <div class="w-full max-w-md space-y-4 rounded-2xl border border-accent-rose/60 bg-studio-panel p-5 shadow-2xl">
      <div class="flex items-start gap-3">
        <ShieldAlert class="mt-0.5 h-5 w-5 shrink-0 text-accent-rose" />
        <div class="space-y-1.5">
          <h3 id="hid-05-danger-title" class="text-sm font-bold text-studio-ink">
            {m.console.btControls.confirmModalTitle}
          </h3>
          <p class="text-xs leading-relaxed text-studio-muted">
            {m.console.btControls.confirmModalBody}
          </p>
        </div>
      </div>

      <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-accent-rose/35 bg-accent-rose/8 p-3 text-xs text-studio-ink">
        <input
          type="checkbox"
          checked={powerOffRiskChecked}
          onchange={(e) => (powerOffRiskChecked = (e.currentTarget as HTMLInputElement).checked)}
          class="mt-0.5 h-4 w-4 accent-[var(--color-accent-rose)]"
        />
        <span>{m.console.btControls.confirmCheckboxLabel}</span>
      </label>

      <div class="flex items-center justify-end gap-2">
        <button
          type="button"
          onclick={closePowerOffConfirm}
          class="rounded-xl border border-studio-border bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          {m.console.btControls.cancelButton}
        </button>
        <button
          type="button"
          disabled={!powerOffRiskChecked}
          onclick={() => void confirmClearBtAndPowerOff()}
          class="inline-flex items-center gap-1.5 rounded-xl bg-accent-rose px-3.5 py-1.5 text-xs font-semibold text-white transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
        >
          <PowerOff class="h-3.5 w-3.5" />
          <span>{m.console.btControls.confirmExecuteButton}</span>
        </button>
      </div>
    </div>
  </div>
{/if}
