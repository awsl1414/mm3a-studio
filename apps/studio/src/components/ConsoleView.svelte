<script lang="ts">
import {
  AlertCircle,
  ArrowLeftRight,
  AudioLines,
  Bluetooth,
  Gamepad2,
  Plus,
  PowerOff,
  RefreshCw,
  Settings2,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Trash2,
  Volume2,
  VolumeX,
  Waves,
  WifiOff,
} from '@lucide/svelte';
import type { Component } from 'svelte';
import {
  ABSOLUTE_VOLUME_QUICK_TARGETS,
  clampPreGainDb,
  EQ_PRESETS,
  INPUT_SOURCES,
  LR_BALANCE_LIMITS,
  PEQ_LIMITS,
  volumeStepToDb,
} from '../lib/constants';
import { formatCommandError } from '../lib/i18n';
import { recommendedPreGainDb } from '../lib/peq-math';
import { deviceStore, eqWorkbenchStore, i18nStore, quickPeqStore } from '../lib/stores';
import { isQuickPeqMatchingHardware, type QuickPeqProfile } from '../lib/stores/quick-peq.svelte';
import PersistencePolicyControl from './PersistencePolicyControl.svelte';
import QuickPeqManagerModal from './QuickPeqManagerModal.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import {
  AppModal,
  LiquidCardSelector,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  SettingRow,
  StatusBanner,
  StudioSlider,
} from './ui';
import VolumeStepControls from './VolumeStepControls.svelte';
import VuMeter from './VuMeter.svelte';

const quickEqItems = EQ_PRESETS.map((preset) => ({ id: preset.id }));
const volumeModeItems = [{ id: 'absolute' as const }, { id: 'relative' as const }];

let showPowerOffConfirmModal = $state(false);
let powerOffRiskChecked = $state(false);
let powerOffSubmitting = $state(false);
let powerOffModalError = $state<string | null>(null);
let showQuickPeqManagerModal = $state(false);
let quickPeqModalInitialTab = $state<'workbench' | 'curated' | 'favorites'>('workbench');
let applyingQuickPeqId = $state<string | null>(null);

let LazyAcousticAssistantSlot = $state.raw<Component<{
  bubblePlacement?: 'top' | 'bottom';
}> | null>(null);
let LazyLinuxUsbAuthCard = $state.raw<Component<{
  variant?: 'inline' | 'card';
  onRetry?: () => void;
}> | null>(null);

let resolvedPlatform = $derived(deviceStore.extendedPlatform);
let isMobileFormFactor = $derived(resolvedPlatform.formFactor === 'mobile');

$effect(() => {
  if (__MM3A_MOBILE_BUILD__) return;
  if (resolvedPlatform.supportsDesktopMascot && !LazyAcousticAssistantSlot) {
    void import('./AcousticAssistantSlot.svelte').then((mod) => {
      LazyAcousticAssistantSlot = mod.default;
    });
  }
  if (resolvedPlatform.os === 'linux' && !resolvedPlatform.isMobile && !LazyLinuxUsbAuthCard) {
    void import('./LinuxUsbAuthCard.svelte').then((mod) => {
      LazyLinuxUsbAuthCard = mod.default;
    });
  }
});

function openQuickPeqManager(tab: 'workbench' | 'curated' | 'favorites' = 'workbench'): void {
  quickPeqModalInitialTab = tab;
  showQuickPeqManagerModal = true;
}

function editQuickPeqInWorkbench(profile: QuickPeqProfile): void {
  eqWorkbenchStore.loadExternalPreset(profile.bands, profile.preGainDb, profile.name);
  deviceStore.activeSection = 'eq_community';
}

async function applyQuickPeqProfile(profile: QuickPeqProfile): Promise<void> {
  if (!deviceStore.canWritePeqHardware) {
    editQuickPeqInWorkbench(profile);
    return;
  }
  if (applyingQuickPeqId) return;
  applyingQuickPeqId = profile.id;
  try {
    const safePreGain = clampPreGainDb(
      Math.min(
        profile.preGainDb,
        recommendedPreGainDb(profile.bands, deviceStore.snapshot.stream.sampleRateHz),
      ),
    );
    const persist = deviceStore.getSwitchPersistenceMode('peq_profile') === 'persistent';
    const ok = await deviceStore.applyPeqBands(profile.bands, safePreGain, persist);
    if (ok) {
      quickPeqStore.setActiveProfileId(profile.id);
      deviceStore.notify({ kind: 'eq_preset_applied', preset: 'CustomPeq' });
    }
  } finally {
    applyingQuickPeqId = null;
  }
}

function isQuickPeqActive(profile: QuickPeqProfile): boolean {
  if (!deviceStore.isOnline || deviceStore.snapshot.eqPreset !== 'CustomPeq') {
    return false;
  }
  if (quickPeqStore.activeProfileId === profile.id) {
    return true;
  }
  return isQuickPeqMatchingHardware(
    profile,
    deviceStore.snapshot.peqBands,
    deviceStore.snapshot.preGainDb,
  );
}

function openPowerOffConfirm(): void {
  if (!deviceStore.canTriggerDangerPowerOff) return;
  powerOffRiskChecked = false;
  powerOffModalError = null;
  showPowerOffConfirmModal = true;
}

function handlePowerOffOpenChange(open: boolean): void {
  if (powerOffSubmitting) return;
  showPowerOffConfirmModal = open;
  if (!open) {
    powerOffRiskChecked = false;
    powerOffModalError = null;
  }
}

async function confirmClearBtAndPowerOff(): Promise<void> {
  if (!powerOffRiskChecked || powerOffSubmitting) return;
  powerOffSubmitting = true;
  powerOffModalError = null;
  try {
    const ok = await deviceStore.clearBtPairAndPowerOff(true);
    if (ok) {
      showPowerOffConfirmModal = false;
      powerOffRiskChecked = false;
    } else if (deviceStore.lastError) {
      powerOffModalError = formatCommandError(deviceStore.lastError, m, i18nStore.locale);
    }
  } finally {
    powerOffSubmitting = false;
  }
}

function handleVolumeInput(value: number): void {
  deviceStore.previewMasterVolume(value);
}

function handleVolumeCommit(value: number): void {
  void deviceStore.commitMasterVolume(value);
}

function handleBalanceInput(value: number): void {
  deviceStore.previewLrBalance(value);
}

function handleBalanceCommit(value: number): void {
  void deviceStore.setLrBalance(value);
}

let quickPeqRows = $derived(
  quickPeqStore.profiles.map((profile) => ({
    profile,
    active: isQuickPeqActive(profile),
    pending: applyingQuickPeqId === profile.id,
  })),
);
let m = $derived(i18nStore.m);
let activeInputCopy = $derived(m.common.inputs[deviceStore.snapshot.inputSource]);
let linuxUsbStatus = $derived(deviceStore.linuxUsbPermission);
let linuxUsbDenied = $derived(
  Boolean(linuxUsbStatus?.supported && linuxUsbStatus.state === 'permission_denied'),
);
let linuxUsbRuleMissing = $derived(
  Boolean(linuxUsbStatus?.supported && linuxUsbStatus.state === 'rule_missing'),
);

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
let formattedVolumeDeltaNotice = $derived.by<string | null>(() => {
  const notice = deviceStore.lastVolumeDeltaNotice;
  if (!notice) return null;
  const deltaText = notice.delta > 0 ? `+${notice.delta}` : `${notice.delta}`;
  return m.console.gainAndImage.relativeStepFeedback(
    deltaText,
    notice.resultVolume,
    deviceStore.snapshot.masterVolumeMax,
  );
});
</script>

<PageContainer>
  {#if !__MM3A_MOBILE_BUILD__ && resolvedPlatform.supportsDesktopMascot && LazyAcousticAssistantSlot}
    <div class="md:hidden">
      <LazyAcousticAssistantSlot bubblePlacement="bottom" />
    </div>
  {/if}

  {#if deviceStore.hydrated && !deviceStore.isOnline}
    {#if !__MM3A_MOBILE_BUILD__ && linuxUsbDenied && LazyLinuxUsbAuthCard}
      <LazyLinuxUsbAuthCard variant="inline" onRetry={() => void deviceStore.refreshSnapshot()} />
    {:else}
      <StatusBanner variant="offline" title={m.console.offlineGuide.title}>
        {#snippet icon()}
          <div class="flex h-10 w-10 items-center justify-center rounded-xl border border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan">
            <WifiOff class="h-5 w-5" />
          </div>
        {/snippet}

        <p>
          {resolvedPlatform.supportsUsbHid
            ? m.console.offlineGuide.body
            : m.console.offlineGuide.bodyBleOnly}
        </p>

        {#snippet action()}
          {#if linuxUsbRuleMissing}
            <button
              type="button"
              onclick={() => (deviceStore.activeSection = 'settings')}
              class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
            >
              <ShieldCheck class="h-3.5 w-3.5 text-accent-cyan" />
              <span>{m.console.offlineGuide.linuxRuleMissingButton}</span>
            </button>
          {/if}

          <button
            type="button"
            onclick={() => void deviceStore.refreshSnapshot()}
            class="studio-btn-primary studio-focus-ring inline-flex items-center justify-center gap-2 rounded-xl bg-accent-amber px-3.5 py-2 text-xs font-semibold text-studio-on-accent"
          >
            <RefreshCw class="h-3.5 w-3.5" />
            <span>{m.console.offlineGuide.retryButton}</span>
          </button>
        {/snippet}
      </StatusBanner>
    {/if}
  {/if}

  <SectionCard
    headingLevel="h2"
    title={m.console.inputMatrix.title}
    subtitle={m.console.inputMatrix.subtitle}
  >
    {#snippet titleBadge()}
      {#if deviceStore.isOnline && !deviceStore.canSwitchInput}
        <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] font-medium text-accent-amber">
          {m.common.requiresTrack.v2Lite}
        </span>
      {/if}
    {/snippet}

    {#snippet headerRight()}
      <span class="rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1 font-mono text-xs text-studio-muted">
        {deviceStore.isOnline
          ? m.console.inputMatrix.currentBadge(deviceStore.activeInputMeta.shortLabel, activeInputCopy.ledName)
          : m.common.connection.disconnected}
      </span>
    {/snippet}

    <LiquidCardSelector
      items={inputSourceItems}
      value={deviceStore.isOnline ? deviceStore.snapshot.inputSource : null}
      disabled={!deviceStore.canSwitchInput}
      accent="amber"
      columnsClass={isMobileFormFactor ? 'grid-cols-2' : 'grid-cols-2 sm:grid-cols-3 lg:grid-cols-5'}
      cardClass={isMobileFormFactor
        ? 'min-h-[60px] items-start p-3.5 text-left'
        : 'items-start p-3 text-left'}
      ariaLabel={m.console.inputMatrix.title}
      slotName="console-input-matrix"
      onSelect={(_, source) => void deviceStore.setInputSource(source.id)}
    >
      {#snippet renderItem(source, _selected, itemDisabled)}
        <div class="mb-2 flex w-full items-center justify-between">
          <span
            class={`h-2.5 w-2.5 rounded-full ring-1 ring-studio-border/80 ${source.ledDotClass}`}
          ></span>
          <span
            class={`font-mono text-[10px] ${
              itemDisabled ? 'text-studio-disabled' : 'text-studio-subtle'
            }`}
          >
            {source.ledName}
          </span>
        </div>
        <span
          class={`text-sm font-semibold ${
            itemDisabled ? 'text-studio-disabled' : 'text-studio-ink'
          }`}
        >
          {source.label}
        </span>
        <span
          class={`mt-0.5 line-clamp-1 text-[11px] leading-snug ${
            itemDisabled ? 'text-studio-disabled' : 'text-studio-muted'
          }`}
        >
          {source.description}
        </span>
      {/snippet}
    </LiquidCardSelector>
  </SectionCard>

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <SectionCard title={m.console.gainAndImage.title} class="lg:col-span-7">
      {#snippet icon()}
        <Volume2 class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      {#snippet headerRight()}
        <button
          type="button"
          disabled={!deviceStore.canControlMasterVolume}
          onclick={() => void deviceStore.toggleMute()}
          class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex min-h-9 items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium ${
            deviceStore.snapshot.muted && deviceStore.canControlMasterVolume
              ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
              : 'border-studio-border bg-studio-surface text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated'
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
      {/snippet}

      {#if deviceStore.hydrated && deviceStore.showStockFlashGuard}
        <StatusBanner
          variant="danger"
          compact
          title={m.console.gainAndImage.flashGuardTitle}
        >
          {#snippet icon()}
            <ShieldAlert class="mt-0.5 h-4 w-4 text-accent-rose" />
          {/snippet}

          <p>{m.console.gainAndImage.flashGuardBody}</p>

          {#snippet action()}
            <button
              type="button"
              onclick={() => (deviceStore.activeSection = 'firmware')}
              class="studio-btn-primary studio-focus-ring shrink-0 rounded-lg bg-accent-amber px-2.5 py-1.5 text-[11px] font-semibold text-studio-on-accent"
            >
              {m.console.gainAndImage.upgradeToV2Lite}
            </button>
          {/snippet}
        </StatusBanner>
      {:else if deviceStore.hydrated && deviceStore.isV2LiteUacVolumeOnly}
        <StatusBanner
          variant="info"
          compact
          title={m.console.gainAndImage.v2LiteUacTitle}
        >
          {#snippet icon()}
            <Volume2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
          {/snippet}

          <p>{m.console.gainAndImage.v2LiteUacBody}</p>

          {#snippet action()}
            <button
              type="button"
              onclick={() => (deviceStore.activeSection = 'firmware')}
              class="studio-btn-primary studio-focus-ring shrink-0 rounded-lg bg-accent-cyan px-2.5 py-1.5 text-[11px] font-semibold text-studio-on-accent"
            >
              {m.console.gainAndImage.upgradeToV2Full}
            </button>
          {/snippet}
        </StatusBanner>
      {/if}

      <div class="rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4">
        <div class="mb-2.5 flex flex-wrap items-center justify-between gap-2">
          <span class="text-xs text-studio-muted">
            {m.console.gainAndImage.masterVolumeLabel(PEQ_LIMITS.MASTER_VOL_MAX)}
          </span>
          <LiquidGlassSegment
            items={volumeModeItems}
            value={deviceStore.volumeControlMode}
            layout="fit"
            role="radiogroup"
            ariaLabel={m.console.gainAndImage.volumeModeAriaLabel}
            slotName="console-volume-mode"
            accent="amber"
            disabled={!deviceStore.canControlMasterVolume}
            trackClass="shrink-0 rounded-lg p-0.5 text-[11px]"
            itemClass="flex items-center justify-center whitespace-nowrap rounded-md px-2.5 py-1 font-medium"
            onChange={(next) => deviceStore.setVolumeControlMode(next)}
          >
            {#snippet item({ item: entry, active })}
              <span
                class={!deviceStore.canControlMasterVolume
                  ? 'text-studio-disabled'
                  : active
                    ? 'text-accent-amber'
                    : 'text-studio-muted'}
              >
                {entry.id === 'absolute'
                  ? m.console.gainAndImage.volumeModeAbsoluteLabel
                  : m.console.gainAndImage.volumeModeRelativeLabel}
              </span>
            {/snippet}
          </LiquidGlassSegment>
        </div>

        <div class="mb-2.5 flex min-h-[36px] flex-wrap items-center justify-between gap-2">
          <div class="flex shrink-0 items-baseline gap-2 font-mono tabular-nums">
            <span class="min-w-[4.75rem] text-2xl font-bold text-studio-ink">
              {#if !deviceStore.isOnline}
                --
              {:else if deviceStore.showStockFlashGuard || deviceStore.isV2LiteUacVolumeOnly}
                {m.common.states.locked}
              {:else if deviceStore.snapshot.muted}
                {m.common.states.mute}
              {:else}
                {displayedVolumePercent}%
              {/if}
            </span>
            <span class="min-w-[6.75rem] text-xs text-accent-amber">
              {deviceStore.displayedVolume}/{deviceStore.snapshot.masterVolumeMax} · {displayedVolumeDb.toFixed(1)} dB
            </span>
          </div>

          {#if deviceStore.volumeControlMode === 'absolute'}
            {#if deviceStore.canControlMasterVolume}
              <div class="flex shrink-0 items-center gap-2">
                <span class="text-[10.5px] text-studio-subtle">
                  {m.console.gainAndImage.absolutePersistenceLabel}
                </span>
                <PersistencePolicyControl
                  switchId="master_volume"
                  disabled={!deviceStore.canControlMasterVolume}
                />
              </div>
            {/if}
          {:else if formattedVolumeDeltaNotice}
            <span
              data-testid="console-volume-delta-notice"
              class="inline-flex shrink-0 items-center rounded-md border border-accent-cyan/45 bg-accent-cyan/12 px-2 py-0.5 font-mono text-[11px] font-semibold text-accent-cyan tabular-nums"
            >
              {formattedVolumeDeltaNotice}
            </span>
          {:else if deviceStore.canControlMasterVolume}
            <span
              title={m.common.persistence.temporaryOnlyTooltip}
              class="inline-flex shrink-0 items-center rounded-md border border-accent-cyan/35 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan"
            >
              {m.common.persistence.temporaryOnlyBadge}
            </span>
          {/if}
        </div>

        {#if deviceStore.volumeControlMode === 'absolute'}
          <StudioSlider
            min={0}
            max={PEQ_LIMITS.MASTER_VOL_MAX}
            step={1}
            disabled={!deviceStore.canControlMasterVolume}
            value={deviceStore.displayedVolume}
            ariaLabel={m.console.gainAndImage.masterVolumeAriaLabel}
            accentColor="var(--color-accent-amber)"
            onpointerdown={() => deviceStore.beginVolumeDrag()}
            onpointerup={() => void deviceStore.endVolumeDrag()}
            onpointercancel={() => void deviceStore.endVolumeDrag()}
            oninput={handleVolumeInput}
            onchange={handleVolumeCommit}
          />
          <div class="mt-1.5 flex justify-between font-mono text-[10px] text-studio-subtle tabular-nums">
            <span>-45.0 dB (0)</span>
            <span>-33.8 dB (4)</span>
            <span>-22.5 dB (8)</span>
            <span>-11.3 dB (12)</span>
            <span>0.0 dB (16)</span>
          </div>

          <div
            role="group"
            aria-label={m.console.gainAndImage.absolutePresetsAriaLabel}
            class="mt-3 grid grid-cols-4 gap-1.5"
          >
            {#each ABSOLUTE_VOLUME_QUICK_TARGETS as target (target.step)}
              <button
                type="button"
                disabled={!deviceStore.canControlMasterVolume}
                aria-label={m.console.gainAndImage.absolutePresetAriaLabel(target.percent, target.step)}
                aria-pressed={deviceStore.canControlMasterVolume &&
                  deviceStore.displayedVolume === target.step}
                onclick={() => void deviceStore.commitMasterVolume(target.step)}
                class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-lg border font-mono text-xs font-semibold tabular-nums ${
                  isMobileFormFactor ? 'min-h-11' : 'min-h-8'
                } ${
                  deviceStore.canControlMasterVolume && deviceStore.displayedVolume === target.step
                    ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
                    : 'border-studio-border bg-studio-surface text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated'
                }`}
              >
                {target.percent}% ({target.step})
              </button>
            {/each}
          </div>

          {#if isMobileFormFactor}
            <div class="mt-3">
              <VolumeStepControls showMuteButton touchFriendly />
            </div>
          {/if}

          <p class="mt-2.5 text-[11px] leading-relaxed text-studio-subtle">
            {m.console.gainAndImage.absoluteModeHint}
          </p>
        {:else}
          <div
            role="progressbar"
            aria-label={m.console.gainAndImage.relativeIndicatorAriaLabel}
            aria-valuemin={0}
            aria-valuemax={deviceStore.snapshot.masterVolumeMax}
            aria-valuenow={deviceStore.displayedVolume}
            class="relative h-2.5 w-full overflow-hidden rounded-full border border-studio-border-soft bg-studio-surface/90"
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

          <div class="mt-3">
            <VolumeStepControls extended={!isMobileFormFactor} showMuteButton touchFriendly={isMobileFormFactor} />
          </div>

          <SettingRow
            surface="plain"
            title={m.console.gainAndImage.relativeUnmuteOnUpTitle}
            description={m.console.gainAndImage.relativeUnmuteOnUpDesc}
            class="mt-3 border-t border-studio-border-soft pt-2.5"
          >
            {#snippet control()}
              <StudioSwitch
                checked={deviceStore.volumeUnmuteOnUp}
                disabled={!deviceStore.canControlMasterVolume}
                label={m.console.gainAndImage.relativeUnmuteOnUpAriaLabel}
                onChange={() => deviceStore.setVolumeUnmuteOnUp(!deviceStore.volumeUnmuteOnUp)}
              />
            {/snippet}
          </SettingRow>

          <p class="mt-2 text-[11px] leading-relaxed text-studio-subtle">
            {m.console.gainAndImage.relativeModeHint}
          </p>
        {/if}
      </div>

      <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4">
        <div class="flex min-h-[36px] flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2">
            <SlidersHorizontal class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-medium text-studio-ink">{m.console.gainAndImage.lrBalanceLabel}</span>
            <PersistencePolicyControl
              switchId="lr_balance"
              disabled={!deviceStore.canControlBalanceAndMono}
            />
            {#if deviceStore.isOnline && !deviceStore.canControlBalanceAndMono}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          </div>
          <div class="flex shrink-0 items-center gap-2 font-mono text-xs tabular-nums">
            <span class="min-w-[6.75rem] text-right text-accent-cyan">
              {deviceStore.displayedBalanceDb === 0
                ? m.console.gainAndImage.lrBalanceCenter
                : `${deviceStore.displayedBalanceDb > 0 ? 'R +' : 'L '}${deviceStore.displayedBalanceDb.toFixed(2)} dB`}
            </span>
            <button
              type="button"
              disabled={deviceStore.displayedBalanceDb === 0 || !deviceStore.canControlBalanceAndMono}
              onclick={() => void deviceStore.setLrBalance(0)}
              class={`rounded border border-studio-border px-1.5 py-0.5 text-[10px] text-studio-muted transition-opacity hover:text-studio-ink ${
                deviceStore.displayedBalanceDb !== 0 && deviceStore.canControlBalanceAndMono
                  ? 'opacity-100'
                  : 'pointer-events-none invisible opacity-0'
              }`}
            >
              {m.console.gainAndImage.lrBalanceReset}
            </button>
          </div>
        </div>

        <StudioSlider
          min={LR_BALANCE_LIMITS.MIN_DB}
          max={LR_BALANCE_LIMITS.MAX_DB}
          step={LR_BALANCE_LIMITS.STEP_DB}
          disabled={!deviceStore.canControlBalanceAndMono}
          value={deviceStore.displayedBalanceDb}
          ariaLabel={m.console.gainAndImage.lrBalanceAriaLabel}
          accentColor="var(--color-accent-cyan)"
          bipolarCenter={0}
          onpointerdown={() => deviceStore.beginBalanceDrag()}
          onpointerup={() => void deviceStore.endBalanceDrag()}
          onpointercancel={() => void deviceStore.endBalanceDrag()}
          oninput={handleBalanceInput}
          onchange={handleBalanceCommit}
        />

        <SettingRow
          surface="plain"
          title={m.console.gainAndImage.monoDownmixTitle}
          description={m.console.gainAndImage.monoDownmixDesc}
          class="border-t border-studio-border-soft pt-3"
        >
          {#snippet badge()}
            <PersistencePolicyControl switchId="mono_downmix" />
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={deviceStore.snapshot.monoDownmix}
              disabled={!deviceStore.canControlBalanceAndMono}
              label={m.console.gainAndImage.monoDownmixAriaLabel}
              onChange={() => void deviceStore.toggleMonoDownmix()}
            />
          {/snippet}
        </SettingRow>
      </div>
    </SectionCard>

    <SectionCard
      title={m.console.quickToggles.title}
      class="flex flex-col justify-between lg:col-span-5"
    >
      {#snippet icon()}
        <AudioLines class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      <div class="space-y-3">
        <SettingRow
          title={m.console.quickToggles.lrSwapTitle}
          description={deviceStore.capabilities.supports_hid_lr_reverse
            ? m.console.quickToggles.lrSwapDescHid
            : m.console.quickToggles.lrSwapDescBle}
        >
          {#snippet icon()}
            <ArrowLeftRight class="h-4 w-4 text-accent-cyan" />
          {/snippet}
          {#snippet badge()}
            <PersistencePolicyControl
              switchId="lr_reverse"
              disabled={!deviceStore.canReverseLr}
            />
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={deviceStore.snapshot.lrReverse}
              disabled={!deviceStore.canReverseLr}
              label={m.console.quickToggles.lrSwapAriaLabel}
              onChange={() => void deviceStore.toggleLrReverse()}
            />
          {/snippet}
        </SettingRow>

        <SettingRow
          title={m.console.quickToggles.btGameTitle}
          description={m.console.quickToggles.btGameDesc}
        >
          {#snippet icon()}
            <Gamepad2 class="h-4 w-4 text-accent-amber" />
          {/snippet}
          {#snippet badge()}
            <PersistencePolicyControl
              switchId="bt_game_mode"
              disabled={!deviceStore.canControlBtGameMode}
            />
            {#if deviceStore.isOnline && !deviceStore.canControlBtGameMode}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={deviceStore.snapshot.btGameMode}
              disabled={!deviceStore.canControlBtGameMode}
              label={m.console.quickToggles.btGameAriaLabel}
              onChange={() => void deviceStore.toggleBtGameMode()}
            />
          {/snippet}
        </SettingRow>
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

        <LiquidGlassSegment
          items={quickEqItems}
          value={deviceStore.isOnline ? deviceStore.snapshot.eqPreset : null}
          layout="wrap"
          role="radiogroup"
          ariaLabel={m.console.quickToggles.quickEqTitle}
          slotName="console-quick-eq"
          accent="cyan"
          disabled={!deviceStore.canSwitchEqPreset}
          trackClass="w-full gap-0.5 p-1"
          itemClass="flex flex-auto items-center justify-center whitespace-nowrap rounded-lg px-1 py-1.5 text-[11px] font-medium"
          onChange={(next) => {
            if (next !== 'CustomPeq') {
              quickPeqStore.setActiveProfileId(null);
            }
            void deviceStore.setEqPreset(next);
          }}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={!deviceStore.canSwitchEqPreset
                ? 'text-studio-disabled'
                : active
                  ? 'text-accent-cyan'
                  : 'text-studio-muted'}
            >
              {m.common.eqPresets[entry.id].label}
            </span>
          {/snippet}
        </LiquidGlassSegment>

        <div class="mt-3 border-t border-studio-border-soft pt-3">
          <div class="mb-2 flex items-center justify-between gap-2">
            <div class="flex min-w-0 items-center gap-1.5">
              <span class="truncate text-[11px] font-semibold text-studio-ink">
                {m.console.quickPeq.sectionTitle}
              </span>
              {#if quickPeqStore.count > 0}
                <span class="rounded border border-studio-border-soft bg-studio-surface px-1.5 py-0.5 font-mono text-[10px] text-studio-subtle tabular-nums">
                  {quickPeqStore.count}
                </span>
              {/if}
            </div>
            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                data-testid="console-quick-peq-add-btn"
                onclick={() => openQuickPeqManager('workbench')}
                class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1 rounded-lg border border-accent-cyan/40 bg-accent-cyan/10 px-2 py-1 text-[10.5px] font-medium text-accent-cyan hover:bg-accent-cyan/18"
              >
                <Plus class="h-3 w-3" />
                <span>{m.console.quickPeq.addButton}</span>
              </button>
              <button
                type="button"
                data-testid="console-quick-peq-manage-btn"
                onclick={() => openQuickPeqManager('curated')}
                class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-surface px-2 py-1 text-[10.5px] font-medium text-studio-muted hover:text-studio-ink"
              >
                <Settings2 class="h-3 w-3" />
                <span>{m.console.quickPeq.manageButton}</span>
              </button>
            </div>
          </div>

          {#if quickPeqStore.profiles.length === 0}
            <p class="text-[11px] leading-relaxed text-studio-subtle">
              {m.console.quickPeq.emptyHint}
            </p>
          {:else}
            <div
              class={isMobileFormFactor
                ? 'flex snap-x snap-proximity gap-2 overflow-x-auto overscroll-x-contain pb-1'
                : 'grid grid-cols-2 gap-1.5'}
            >
              {#each quickPeqRows as { profile, active, pending } (profile.id)}
                <div
                  data-testid="console-quick-peq-item"
                  class={`flex min-w-0 items-center rounded-lg border transition-colors ${
                    isMobileFormFactor ? 'min-h-[44px] shrink-0 snap-center' : ''
                  } ${
                    active
                      ? 'border-accent-cyan/55 bg-accent-cyan/14 text-accent-cyan'
                      : 'border-studio-border bg-studio-surface/90 text-studio-ink hover:border-studio-muted/50'
                  }`}
                >
                  <button
                    type="button"
                    disabled={pending}
                    title={deviceStore.canWritePeqHardware
                      ? m.console.quickPeq.applyTooltip(profile.name)
                      : m.console.quickPeq.previewTooltip(profile.name)}
                    onclick={() => void applyQuickPeqProfile(profile)}
                    class="studio-focus-ring flex min-w-0 flex-1 items-center gap-1.5 rounded-l-lg px-2 py-1.5 text-left text-[11px] font-medium"
                  >
                    <span
                      class={`h-1.5 w-1.5 shrink-0 rounded-full ${
                        active ? 'bg-accent-cyan' : 'bg-studio-border'
                      }`}
                    ></span>
                    <span class="truncate">{profile.name}</span>
                  </button>
                  <button
                    type="button"
                    aria-label={`${m.console.quickPeq.editInWorkbenchTooltip} ${profile.name}`}
                    title={m.console.quickPeq.editInWorkbenchTooltip}
                    onclick={() => editQuickPeqInWorkbench(profile)}
                    class="studio-focus-ring shrink-0 rounded-r-lg px-1.5 py-1.5 text-studio-subtle transition-colors hover:text-accent-amber"
                  >
                    <SlidersHorizontal class="h-3 w-3" />
                  </button>
                </div>
              {/each}
            </div>
            {#if !deviceStore.canWritePeqHardware}
              <p class="mt-1.5 text-[10.5px] leading-snug text-studio-subtle">
                {m.console.quickPeq.previewOnlyHint}
              </p>
            {/if}
          {/if}
        </div>
      </div>
    </SectionCard>
  </div>

  <VuMeter />

  <SectionCard title={m.console.btControls.title} subtitle={m.console.btControls.subtitle}>
    {#snippet icon()}
      <Bluetooth class="mt-0.5 h-4 w-4 text-led-bt" />
    {/snippet}

    {#snippet titleBadge()}
      {#if deviceStore.isOnline && !deviceStore.canUseBtAdvanced}
        <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
          {m.common.requiresTrack.v2Full}
        </span>
      {/if}
    {/snippet}

    {#snippet headerRight()}
      <button
        type="button"
        disabled={!deviceStore.canUseBtAdvanced}
        onclick={() => void deviceStore.btEnterPairing()}
        class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated"
      >
        <Bluetooth class="h-3.5 w-3.5 text-led-bt" />
        <span>{m.console.btControls.enterPairingButton}</span>
      </button>

      <button
        type="button"
        disabled={!deviceStore.canUseBtAdvanced}
        onclick={() => void deviceStore.btClearPdl()}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
      >
        <Trash2 class="h-3.5 w-3.5 text-accent-amber" />
        <span>{m.console.btControls.clearPdlButton}</span>
      </button>

      <button
        type="button"
        disabled={!deviceStore.canTriggerDangerPowerOff}
        onclick={openPowerOffConfirm}
        class="studio-btn-danger studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-accent-rose/55 bg-accent-rose/12 px-3 py-1.5 text-xs font-semibold text-accent-rose hover:bg-accent-rose/20"
      >
        <PowerOff class="h-3.5 w-3.5" />
        <span>{m.console.btControls.dangerPowerOffButton}</span>
        <span class="rounded bg-accent-rose/20 px-1.5 py-0.5 font-mono text-[10px]">
          {m.console.btControls.dangerBadge}
        </span>
      </button>
    {/snippet}
  </SectionCard>
</PageContainer>

<AppModal
  open={showPowerOffConfirmModal}
  onOpenChange={handlePowerOffOpenChange}
  title={m.console.btControls.confirmModalTitle}
  subtitle={m.console.btControls.confirmModalBody}
  tone="danger"
  closeDisabled={powerOffSubmitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-rose" />
  {/snippet}

  <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-accent-rose/35 bg-accent-rose/8 p-3 text-xs text-studio-ink">
    <input
      type="checkbox"
      disabled={powerOffSubmitting}
      checked={powerOffRiskChecked}
      onchange={(e) => (powerOffRiskChecked = (e.currentTarget as HTMLInputElement).checked)}
      class="mt-0.5 h-4 w-4 accent-[#e11d48]"
    />
    <span>{m.console.btControls.confirmCheckboxLabel}</span>
  </label>

  {#if powerOffModalError}
    <div
      role="alert"
      class="flex items-start gap-2 rounded-xl border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-accent-rose"
    >
      <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
      <span>{powerOffModalError}</span>
    </div>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      disabled={powerOffSubmitting}
      onclick={() => handlePowerOffOpenChange(false)}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-xl border border-studio-border bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.console.btControls.cancelButton}
    </button>
    <button
      type="button"
      disabled={!powerOffRiskChecked || powerOffSubmitting}
      onclick={() => void confirmClearBtAndPowerOff()}
      class="studio-btn-danger studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-xl border border-transparent bg-[#e11d48] px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-[#be123c]"
    >
      <PowerOff class="h-3.5 w-3.5" />
      <span>{m.console.btControls.confirmExecuteButton}</span>
    </button>
  {/snippet}
</AppModal>

<QuickPeqManagerModal
  open={showQuickPeqManagerModal}
  initialTab={quickPeqModalInitialTab}
  onOpenChange={(next) => (showQuickPeqManagerModal = next)}
  onApplyProfile={(profile) => void applyQuickPeqProfile(profile)}
  onEditInWorkbench={editQuickPeqInWorkbench}
/>
