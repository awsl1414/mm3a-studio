<script lang="ts">
import {
  ArrowLeftRight,
  AudioLines,
  ShieldAlert,
  SlidersHorizontal,
  Volume2,
  VolumeX,
  Waves,
} from '@lucide/svelte';
import type { Component } from 'svelte';
import {
  EQ_PRESETS,
  getAbsoluteVolumeQuickTargets,
  getVolumeScaleTicks,
  INPUT_SOURCES,
  LR_BALANCE_LIMITS,
  volumeStepToDb,
} from '../lib/constants';
import { deviceStore, eqWorkbenchStore, quickPeqStore } from '../lib/stores';
import type { QuickPeqProfile } from '../lib/stores/quick-peq.svelte';
import { isQuickPeqProfileActive } from '../lib/stores/quick-peq.svelte';
import { createActiveGate, useViewActive, useViewI18n } from '../lib/view-active-context';
import ConsoleFirmwareUpdateStrip from './console/ConsoleFirmwareUpdateStrip.svelte';
import ConsoleMobileOfflineBanner from './console/ConsoleMobileOfflineBanner.svelte';
import ConsoleQuickPeqSection from './console/ConsoleQuickPeqSection.svelte';
import ContextualGuideSlot from './onboarding/ContextualGuideSlot.svelte';
import PersistencePolicyControl from './PersistencePolicyControl.svelte';
import QuickPeqManagerModal from './QuickPeqManagerModal.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import {
  InfoTip,
  LiquidCardSelector,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  SettingRow,
  StudioSlider,
} from './ui';
import VolumeStepControls from './VolumeStepControls.svelte';
import VuMeter from './VuMeter.svelte';

const volumeModeItems = [{ id: 'absolute' as const }, { id: 'relative' as const }];

let showQuickPeqManagerModal = $state(false);
let quickPeqModalInitialTab = $state<'workbench' | 'curated' | 'favorites'>('workbench');

let LazyAcousticAssistantSlot = $state.raw<Component<{
  bubblePlacement?: 'top' | 'bottom';
}> | null>(null);
let LazyLinuxUsbAuthCard = $state.raw<Component<{
  variant?: 'inline' | 'card';
  onRetry?: () => void;
}> | null>(null);

let isNarrowViewport = $state(
  typeof window !== 'undefined' && typeof window.matchMedia === 'function'
    ? window.matchMedia('(max-width: 767px)').matches
    : false,
);

let resolvedPlatform = $derived(deviceStore.extendedPlatform);
let isMobileFormFactor = $derived(resolvedPlatform.formFactor === 'mobile');

$effect(() => {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
  const mq = window.matchMedia('(max-width: 767px)');
  isNarrowViewport = mq.matches;
  const onChange = (event: MediaQueryListEvent) => {
    isNarrowViewport = event.matches;
  };
  mq.addEventListener('change', onChange);
  return () => {
    mq.removeEventListener('change', onChange);
  };
});

$effect(() => {
  if (__MM3A_MOBILE_BUILD__) return;
  if (isNarrowViewport && resolvedPlatform.supportsDesktopMascot && !LazyAcousticAssistantSlot) {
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
  if (deviceStore.isOtaLocked) return;
  eqWorkbenchStore.loadExternalPreset(profile.bands, profile.preGainDb, profile.name);
  deviceStore.navigateSection('eq_community');
}

async function applyQuickPeqProfile(profile: QuickPeqProfile): Promise<void> {
  if (deviceStore.isOtaLocked) return;
  await quickPeqStore.applyProfile(profile, editQuickPeqInWorkbench);
}

const handleVolumeInput = (value: number) => deviceStore.previewMasterVolume(value);
const handleVolumeCommit = (value: number) => void deviceStore.commitMasterVolume(value);
const handleBalanceInput = (value: number) => deviceStore.previewLrBalance(value);
const handleBalanceCommit = (value: number) => void deviceStore.setLrBalance(value);

const isViewActive = useViewActive();
const gate = createActiveGate(isViewActive);
const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let consoleState = $derived.by(
  gate(() => {
    const snap = deviceStore.snapshot;
    return {
      hydrated: deviceStore.hydrated,
      isOnline: deviceStore.isOnline,
      isConnecting: deviceStore.isConnecting,
      isOtaLocked: deviceStore.isOtaLocked,
      canSwitchInput: deviceStore.canSwitchInput,
      canControlMasterVolume: deviceStore.canControlMasterVolume,
      canControlBalanceAndMono: deviceStore.canControlBalanceAndMono,
      canSwitchEqPreset: deviceStore.canSwitchEqPreset,
      canReverseLr: deviceStore.canReverseLr,
      canWritePeqHardware: deviceStore.canWritePeqHardware,
      supportsHidLrReverse: deviceStore.capabilities.supports_hid_lr_reverse,
      showStockFlashGuard: deviceStore.showStockFlashGuard,
      stockVolumeNoticeKind: deviceStore.stockVolumeNoticeKind,
      canReadMasterVolume: deviceStore.canReadMasterVolume,
      isV2LiteUacVolumeOnly: deviceStore.isV2LiteUacVolumeOnly,
      showLegacyV2VolumeHint: deviceStore.showLegacyV2VolumeHint,
      displayedInputSource: deviceStore.displayedInputSource,
      inputSwitchBusy: deviceStore.inputSwitchBusy,
      activeInputShortLabel: deviceStore.activeInputMeta.shortLabel,
      displayedVolume: deviceStore.displayedVolume,
      masterVolumeMax: snap.masterVolumeMax,
      muted: snap.muted,
      monoDownmix: snap.monoDownmix,
      lrReverse: snap.lrReverse,
      eqPreset: snap.eqPreset,
      displayedBalanceDb: deviceStore.displayedBalanceDb,
      volumeControlMode: deviceStore.volumeControlMode,
      volumeUnmuteOnUp: deviceStore.volumeUnmuteOnUp,
      lastVolumeDeltaNotice: deviceStore.lastVolumeDeltaNotice,
      quickPeqCount: quickPeqStore.count,
      quickPeqEmpty: quickPeqStore.profiles.length === 0,
    };
  }),
);

let quickPeqRows = $derived.by(
  gate(() =>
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
  ),
);
let activeInputCopy = $derived(m.common.inputs[consoleState.displayedInputSource]);
let linuxUsbStatus = $derived.by(gate(() => deviceStore.linuxUsbPermission));
let linuxUsbDenied = $derived(
  Boolean(linuxUsbStatus?.supported && linuxUsbStatus.state === 'permission_denied'),
);
let isAndroidTransportPending = $derived(
  resolvedPlatform.os === 'android' && !consoleState.isOnline && !deviceStore.isPreviewMode,
);

let quickEqItems = $derived(
  EQ_PRESETS.map((preset) => ({
    id: preset.id,
    title: `${m.common.eqPresets[preset.id].label} — ${m.common.eqPresets[preset.id].subtitle}`,
  })),
);
let inputSourceItems = $derived(
  INPUT_SOURCES.map((source) => ({
    ...source,
    ...m.common.inputs[source.id],
  })),
);
let displayedVolumeDb = $derived(
  volumeStepToDb(consoleState.displayedVolume, consoleState.masterVolumeMax),
);
let volumeScaleTicks = $derived(getVolumeScaleTicks(consoleState.masterVolumeMax));
let volumeQuickTargets = $derived(getAbsoluteVolumeQuickTargets(consoleState.masterVolumeMax));
let displayedVolumePercent = $derived(
  Math.round((consoleState.displayedVolume / Math.max(1, consoleState.masterVolumeMax)) * 100),
);
let stockFlashGuardCopy = $derived.by(() => {
  if (consoleState.stockVolumeNoticeKind === 'usb') {
    return {
      title: m.console.gainAndImage.flashGuardUsbTitle,
      body: m.console.gainAndImage.flashGuardUsbBody,
    };
  }
  if (consoleState.stockVolumeNoticeKind === 'bluetooth') {
    return {
      title: m.console.gainAndImage.flashGuardBtTitle,
      body: m.console.gainAndImage.flashGuardBtBody,
    };
  }
  return {
    title: m.console.gainAndImage.flashGuardTitle,
    body: m.console.gainAndImage.flashGuardBody,
  };
});
let activeVolumeModeHint = $derived(
  consoleState.volumeControlMode === 'absolute'
    ? m.console.gainAndImage.absoluteModeHint
    : m.console.gainAndImage.relativeModeHint,
);
let formattedVolumeDeltaNotice = $derived.by<string | null>(() => {
  const notice = consoleState.lastVolumeDeltaNotice;
  if (!notice) return null;
  const deltaText = notice.delta > 0 ? `+${notice.delta}` : `${notice.delta}`;
  return m.console.gainAndImage.relativeStepFeedback(
    deltaText,
    notice.resultVolume,
    consoleState.masterVolumeMax,
  );
});
</script>

<PageContainer>
  <ConsoleFirmwareUpdateStrip />

  {#if !__MM3A_MOBILE_BUILD__ && isNarrowViewport && resolvedPlatform.supportsDesktopMascot && LazyAcousticAssistantSlot}
    <div class="md:hidden">
      <LazyAcousticAssistantSlot bubblePlacement="bottom" />
    </div>
  {/if}

  {#if consoleState.hydrated && !consoleState.isOnline && !consoleState.isConnecting && !__MM3A_MOBILE_BUILD__ && linuxUsbDenied && LazyLinuxUsbAuthCard}
    <LazyLinuxUsbAuthCard variant="inline" onRetry={() => void deviceStore.refreshSnapshot()} />
  {:else if isMobileFormFactor && consoleState.hydrated && !consoleState.isOnline && !consoleState.isConnecting}
    <ConsoleMobileOfflineBanner
      {isAndroidTransportPending}
      supportsUsbHid={resolvedPlatform.supportsUsbHid}
      isOtaLocked={consoleState.isOtaLocked}
      onOpenEqWorkbench={() => deviceStore.navigateSection('eq_community')}
      onRetryConnect={() => void deviceStore.refreshSnapshot()}
    />
  {/if}

  <ContextualGuideSlot view="console" />

  <SectionCard headingLevel="h2" title={m.console.inputMatrix.title}>
    {#snippet titleBadge()}
      {#if consoleState.isOnline && !consoleState.canSwitchInput && !consoleState.isOtaLocked}
        <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] font-medium text-accent-amber">
          {m.common.requiresTrack.v2Lite}
        </span>
      {/if}
    {/snippet}

    {#snippet headerRight()}
      {#if consoleState.isOnline}
        <span
          data-testid="console-input-status-badge"
          aria-busy={consoleState.inputSwitchBusy}
          aria-live="polite"
          class={`inline-flex h-6 items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-medium whitespace-nowrap transition-colors duration-150 ${
            consoleState.inputSwitchBusy
              ? 'border-accent-amber/35 bg-accent-amber/10 text-accent-amber'
              : 'border-transparent bg-studio-surface font-mono text-studio-muted'
          }`}
        >
          {#if consoleState.inputSwitchBusy}
            <span
              class="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-accent-amber"
              aria-hidden="true"
            ></span>
          {/if}
          <span class="tabular-nums">
            {consoleState.inputSwitchBusy
              ? m.console.inputMatrix.switchingBadge(activeInputCopy.label)
              : m.console.inputMatrix.currentBadge(consoleState.activeInputShortLabel, activeInputCopy.ledName)}
          </span>
        </span>
      {/if}
    {/snippet}

    <LiquidCardSelector
      items={inputSourceItems}
      value={consoleState.isOnline ? consoleState.displayedInputSource : null}
      disabled={!consoleState.canSwitchInput}
      accent="amber"
      columnsClass={isMobileFormFactor
        ? 'grid-cols-2 [&>button:last-of-type:nth-of-type(odd)]:col-span-2'
        : 'grid-cols-2 sm:grid-cols-3 lg:grid-cols-5'}
      cardClass={isMobileFormFactor
        ? 'min-h-[60px] items-start p-3.5 text-left'
        : 'items-start p-3 text-left'}
      ariaLabel={m.console.inputMatrix.title}
      slotName="console-input-matrix"
      onSelect={(_, source) => void deviceStore.setInputSource(source.id)}
    >
      {#snippet renderItem(source, _selected, itemDisabled)}
        <div class="mb-2 flex w-full items-center justify-between">
          <span class={`h-2.5 w-2.5 rounded-full ${source.id === 'Usb' ? '' : 'ring-1 ring-studio-border/80'} ${source.ledDotClass}`}></span>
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

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12 lg:items-start">
    <SectionCard title={m.console.gainAndImage.title} class="lg:col-span-7">
      {#snippet icon()}
        <Volume2 class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      {#snippet headerRight()}
        <button
          type="button"
          disabled={!consoleState.canControlMasterVolume}
          onclick={() => void deviceStore.toggleMute()}
          class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex min-h-9 items-center gap-1.5 rounded-full border px-3.5 py-1.5 text-xs font-medium ${
            consoleState.muted && consoleState.canControlMasterVolume
              ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
              : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated'
          }`}
        >
          {#if consoleState.muted}
            <VolumeX class="h-3.5 w-3.5" />
            <span>{m.console.gainAndImage.mutedAction}</span>
          {:else}
            <Volume2 class="h-3.5 w-3.5" />
            <span>{m.console.gainAndImage.muteAction}</span>
          {/if}
        </button>
      {/snippet}

      {#if consoleState.hydrated && consoleState.showStockFlashGuard}
        <div
          data-testid="console-stock-volume-notice"
          data-stock-volume-kind={consoleState.stockVolumeNoticeKind}
          class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-accent-rose/40 bg-accent-rose/10 px-3 py-2 text-xs"
        >
          <div class="flex min-w-0 items-center gap-1.5">
            <ShieldAlert class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
            <span class="font-medium text-studio-ink">{stockFlashGuardCopy.title}</span>
            <InfoTip
              text={stockFlashGuardCopy.body}
              title={stockFlashGuardCopy.title}
            />
          </div>
          <button
            type="button"
            onclick={() => deviceStore.navigateSection('firmware')}
            class="studio-btn-primary studio-focus-ring shrink-0 rounded-full bg-accent-amber px-3 py-1 text-[11px] font-semibold text-studio-on-accent"
          >
            {m.console.gainAndImage.upgradeToV2Lite}
          </button>
        </div>
      {:else if consoleState.hydrated && consoleState.isV2LiteUacVolumeOnly}
        <div
          class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-accent-cyan/40 bg-accent-cyan/10 px-3 py-2 text-xs"
        >
          <div class="flex min-w-0 items-center gap-1.5">
            <Volume2 class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
            <span class="font-medium text-studio-ink">{m.console.gainAndImage.v2LiteUacTitle}</span>
            <InfoTip
              text={m.console.gainAndImage.v2LiteUacBody}
              title={m.console.gainAndImage.v2LiteUacTitle}
            />
          </div>
          <button
            type="button"
            onclick={() => deviceStore.navigateSection('firmware')}
            class="studio-btn-primary studio-focus-ring shrink-0 rounded-full bg-accent-cyan px-3 py-1 text-[11px] font-semibold text-studio-on-accent"
          >
            {m.console.gainAndImage.upgradeToV2Full}
          </button>
        </div>
      {/if}

      <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5 sm:p-4">
        <div class="mb-2.5 flex flex-wrap items-center justify-between gap-2">
          <span class="text-xs font-medium text-studio-muted">
            {m.console.gainAndImage.masterVolumeLabel}
          </span>
          <div class="flex shrink-0 items-center gap-1.5">
            <LiquidGlassSegment
              items={volumeModeItems}
              value={consoleState.volumeControlMode}
              layout="fit"
              role="radiogroup"
              ariaLabel={m.console.gainAndImage.volumeModeAriaLabel}
              slotName="console-volume-mode"
              accent="amber"
              disabled={!consoleState.canControlMasterVolume}
              trackClass="shrink-0 rounded-full p-0.5 text-[11px] [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
              itemClass={isMobileFormFactor
                ? 'flex min-h-[40px] items-center justify-center whitespace-nowrap rounded-full px-3 py-1.5 font-medium'
                : 'flex items-center justify-center whitespace-nowrap rounded-full px-2.5 py-1 font-medium'}
              onChange={(next) => deviceStore.setVolumeControlMode(next)}
            >
              {#snippet item({ item: entry, active })}
                <span
                  class={!consoleState.canControlMasterVolume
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
            <InfoTip
              title={m.console.gainAndImage.volumeModeInfoTitle}
              testId="console-volume-mode-tip"
            >
              <p>{activeVolumeModeHint}</p>
              <div
                data-testid="console-volume-scale-note"
                class="mt-2 border-t border-[var(--studio-card-border-soft)] pt-2"
              >
                <p class="mb-0.5 text-[11px] font-semibold text-studio-ink">
                  {m.console.gainAndImage.volumeScaleSyncTitle}
                </p>
                <p>{m.console.gainAndImage.volumeScaleSyncNote}</p>
              </div>
            </InfoTip>
          </div>
        </div>

        <div class="mb-2.5 flex min-h-[36px] flex-wrap items-center justify-between gap-2">
          <div class="flex shrink-0 items-baseline gap-2 font-mono tabular-nums">
            <span
              data-testid="console-volume-primary"
              class="min-w-[4.75rem] text-2xl font-bold text-studio-ink"
            >
              {#if !consoleState.isOnline}
                --
              {:else if !consoleState.canReadMasterVolume}
                —
              {:else if consoleState.showStockFlashGuard || consoleState.isV2LiteUacVolumeOnly}
                {m.common.states.locked}
              {:else if consoleState.muted}
                {m.common.states.mute}
              {:else}
                {displayedVolumePercent}%
              {/if}
            </span>
            <span
              data-testid="console-volume-secondary"
              class={`min-w-[6.75rem] shrink-0 whitespace-nowrap text-xs ${
                consoleState.isOnline && consoleState.canReadMasterVolume
                  ? 'text-accent-amber'
                  : 'text-studio-subtle'
              }`}
            >
              {#if !consoleState.isOnline}
                —
              {:else if !consoleState.canReadMasterVolume}
                {m.console.gainAndImage.volumeUnreadableLabel}
              {:else}
                {consoleState.displayedVolume}/{consoleState.masterVolumeMax} · {displayedVolumeDb.toFixed(1)} dB
              {/if}
            </span>
          </div>

          {#if consoleState.volumeControlMode === 'absolute'}
            {#if consoleState.canControlMasterVolume}
              <div class="flex shrink-0 items-center gap-2">
                <span class="text-[10.5px] text-studio-subtle">
                  {m.console.gainAndImage.absolutePersistenceLabel}
                </span>
                <PersistencePolicyControl
                  switchId="master_volume"
                  disabled={!consoleState.canControlMasterVolume}
                />
              </div>
            {/if}
          {:else if formattedVolumeDeltaNotice}
            <span
              data-testid="console-volume-delta-notice"
              class="inline-flex shrink-0 items-center rounded-full border border-accent-cyan/45 bg-accent-cyan/12 px-2.5 py-0.5 font-mono text-[11px] font-semibold text-accent-cyan tabular-nums"
            >
              {formattedVolumeDeltaNotice}
            </span>
          {:else if consoleState.canControlMasterVolume}
            <div class="inline-flex shrink-0 items-center gap-1">
              <span
                title={m.console.gainAndImage.relativeTempOnlyHint}
                class="inline-flex shrink-0 items-center rounded-full border border-accent-cyan/35 bg-accent-cyan/10 px-2.5 py-0.5 text-[10px] font-medium text-accent-cyan"
              >
                {m.common.persistence.temporaryOnlyBadge}
              </span>
              <InfoTip
                text={m.console.gainAndImage.relativeTempOnlyHint}
                title={m.common.persistence.temporaryOnlyBadge}
              />
            </div>
          {/if}
        </div>

        {#if consoleState.volumeControlMode === 'absolute'}
          <StudioSlider
            min={0}
            max={consoleState.masterVolumeMax}
            step={1}
            disabled={!consoleState.canControlMasterVolume}
            value={consoleState.displayedVolume}
            ariaLabel={m.console.gainAndImage.masterVolumeAriaLabel}
            accentColor="var(--color-accent-amber)"
            onpointerdown={() => deviceStore.beginVolumeDrag()}
            onpointerup={() => void deviceStore.endVolumeDrag()}
            onpointercancel={() => void deviceStore.endVolumeDrag(undefined, { cancelled: true })}
            oninput={handleVolumeInput}
            onchange={handleVolumeCommit}
          />
          <div class="mt-1.5 flex justify-between font-mono text-[10px] text-studio-subtle tabular-nums">
            {#each volumeScaleTicks as tick (tick.step)}
              <span class="whitespace-nowrap">
                {isMobileFormFactor ? tick.mobileLabel : tick.desktopLabel}
              </span>
            {/each}
          </div>

          <div
            role="group"
            aria-label={m.console.gainAndImage.absolutePresetsAriaLabel}
            class="mt-3 grid grid-cols-4 gap-1.5"
          >
            {#each volumeQuickTargets as target (target.step)}
              <button
                type="button"
                disabled={!consoleState.canControlMasterVolume}
                aria-label={m.console.gainAndImage.absolutePresetAriaLabel(target.percent, target.step)}
                aria-pressed={consoleState.canControlMasterVolume &&
                  consoleState.displayedVolume === target.step}
                onclick={() => void deviceStore.commitMasterVolume(target.step)}
                class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center justify-center rounded-full border px-1.5 font-mono font-semibold whitespace-nowrap tabular-nums ${
                  isMobileFormFactor ? 'min-h-11 text-[11px]' : 'min-h-8 text-xs'
                } ${
                  consoleState.canControlMasterVolume && consoleState.displayedVolume === target.step
                    ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
                    : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated'
                }`}
              >
                {target.label}
              </button>
            {/each}
          </div>

          {#if isMobileFormFactor}
            <div class="mt-3">
              <VolumeStepControls showMuteButton={false} touchFriendly />
            </div>
          {/if}
        {:else}
          <div
            role="progressbar"
            aria-label={m.console.gainAndImage.relativeIndicatorAriaLabel}
            aria-valuemin={0}
            aria-valuemax={consoleState.masterVolumeMax}
            aria-valuenow={consoleState.displayedVolume}
            class="relative h-2.5 w-full overflow-hidden rounded-full border-0 bg-studio-elevated"
          >
            <div
              class={`h-full rounded-full transition-[width] duration-150 ${
                !consoleState.canControlMasterVolume
                  ? 'bg-studio-border'
                  : consoleState.muted
                    ? 'bg-accent-rose/70'
                    : 'bg-accent-amber'
              }`}
              style:width={`${displayedVolumePercent}%`}
            ></div>
          </div>

          <div class="mt-3">
            <VolumeStepControls extended={!isMobileFormFactor} showMuteButton={!isMobileFormFactor} touchFriendly={isMobileFormFactor} />
          </div>

          <SettingRow
            surface="plain"
            title={m.console.gainAndImage.relativeUnmuteOnUpTitle}
            description={m.console.gainAndImage.relativeUnmuteOnUpDesc}
            class="mt-3 border-t border-studio-border-soft pt-2.5"
          >
            {#snippet control()}
              <StudioSwitch
                checked={consoleState.volumeUnmuteOnUp}
                disabled={!consoleState.canControlMasterVolume}
                label={m.console.gainAndImage.relativeUnmuteOnUpAriaLabel}
                onChange={() => deviceStore.setVolumeUnmuteOnUp(!deviceStore.volumeUnmuteOnUp)}
              />
            {/snippet}
          </SettingRow>
        {/if}

        {#if consoleState.showLegacyV2VolumeHint}
          <button
            type="button"
            data-testid="console-legacy-v2-volume-hint"
            onclick={() => deviceStore.navigateSection('firmware')}
            class={`studio-focus-ring mt-3 inline-flex max-w-full cursor-pointer items-center rounded-full border border-accent-amber/40 bg-accent-amber/12 px-3 text-left text-[11px] font-medium text-accent-amber transition-colors hover:border-accent-amber/60 hover:bg-accent-amber/18 ${
              isMobileFormFactor ? 'min-h-[44px] py-2 leading-snug' : 'py-1 leading-tight'
            }`}
          >
            <span class="min-w-0">{m.console.gainAndImage.legacyV2FineVolumeHint}</span>
          </button>
        {/if}
      </div>

      <div class="space-y-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5 sm:p-4">
        <div class="flex min-h-[36px] flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2">
            <SlidersHorizontal class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-medium text-studio-ink">{m.console.gainAndImage.lrBalanceLabel}</span>
            {#if consoleState.canControlBalanceAndMono}
              <PersistencePolicyControl
                switchId="lr_balance"
                disabled={!consoleState.canControlBalanceAndMono}
              />
            {:else if consoleState.isOnline && !consoleState.isOtaLocked}
              <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          </div>
          <div class="flex shrink-0 items-center gap-2 font-mono text-xs tabular-nums">
            <span class="min-w-[6.75rem] text-right text-accent-cyan">
              {consoleState.displayedBalanceDb === 0
                ? m.console.gainAndImage.lrBalanceCenter
                : `${consoleState.displayedBalanceDb > 0 ? 'R +' : 'L '}${consoleState.displayedBalanceDb.toFixed(2)} dB`}
            </span>
            <button
              type="button"
              disabled={consoleState.displayedBalanceDb === 0 || !consoleState.canControlBalanceAndMono}
              onclick={() => void deviceStore.setLrBalance(0)}
              class={`studio-mobile-hit-slop rounded-full border border-[var(--studio-card-border)] px-2 py-0.5 text-[10px] text-studio-muted transition-opacity hover:text-studio-ink ${
                consoleState.displayedBalanceDb !== 0 && consoleState.canControlBalanceAndMono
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
          disabled={!consoleState.canControlBalanceAndMono}
          value={consoleState.displayedBalanceDb}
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
          infoTip={m.console.gainAndImage.monoDownmixDesc}
          class="border-t border-studio-border-soft pt-3"
        >
          {#snippet badge()}
            {#if consoleState.canControlBalanceAndMono}
              <PersistencePolicyControl switchId="mono_downmix" disabled={!consoleState.canControlBalanceAndMono} />
            {:else if consoleState.isOnline && !consoleState.isOtaLocked}
              <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={consoleState.monoDownmix}
              disabled={!consoleState.canControlBalanceAndMono}
              label={m.console.gainAndImage.monoDownmixAriaLabel}
              onChange={() => void deviceStore.toggleMonoDownmix()}
            />
          {/snippet}
        </SettingRow>
      </div>

      <VuMeter embedded />
    </SectionCard>

    <SectionCard
      title={m.console.quickToggles.title}
      class="lg:col-span-5"
    >
      {#snippet icon()}
        <AudioLines class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      <div class="space-y-3">
        <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5 sm:p-4">
          <div class="mb-2.5 flex items-center justify-between">
            <div class="flex items-center gap-1.5">
              <Waves class="h-3.5 w-3.5 text-accent-cyan" />
              <span class="text-xs font-semibold text-studio-ink">{m.console.quickToggles.quickEqTitle}</span>
            </div>
            <button
              type="button"
              onclick={() => deviceStore.navigateSection('eq_community')}
              class="studio-mobile-hit-slop text-[11px] font-medium text-accent-amber hover:underline"
            >
              {m.console.quickToggles.openPeqLink}
            </button>
          </div>

          <div data-testid="console-quick-eq-container" class={isMobileFormFactor ? 'studio-scroll-strip-hidden -mx-1 overflow-x-auto overscroll-x-contain px-1' : ''}>
            <LiquidGlassSegment
              items={quickEqItems}
              value={consoleState.isOnline ? consoleState.eqPreset : null}
              layout={isMobileFormFactor ? 'fit' : 'equal'}
              role="radiogroup"
              ariaLabel={m.console.quickToggles.quickEqTitle}
              slotName="console-quick-eq"
              accent="cyan"
              disabled={!consoleState.canSwitchEqPreset}
              trackClass={isMobileFormFactor ? 'w-max min-w-full gap-1 p-1' : 'w-full gap-0.5 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]'}
              itemClass={isMobileFormFactor ? 'flex min-h-[40px] flex-1 shrink-0 items-center justify-center whitespace-nowrap px-3 py-1.5 text-xs font-medium' : 'flex items-center justify-center rounded-full px-1.5 py-1.5 text-[11.5px] font-medium whitespace-nowrap'}
              onChange={(next) => {
                if (next !== 'CustomPeq') quickPeqStore.setActiveProfileId(null);
                void deviceStore.setEqPreset(next);
              }}
            >
              {#snippet item({ item: entry, active })}
                <span class={!consoleState.canSwitchEqPreset ? 'text-studio-disabled' : active ? 'text-accent-cyan' : 'text-studio-muted'}>
                  {isMobileFormFactor ? m.common.eqPresets[entry.id].label : m.common.eqPresets[entry.id].trayLabel}
                </span>
              {/snippet}
            </LiquidGlassSegment>
          </div>

          <ConsoleQuickPeqSection
            rows={quickPeqRows}
            quickPeqCount={consoleState.quickPeqCount}
            quickPeqEmpty={consoleState.quickPeqEmpty}
            canWritePeqHardware={consoleState.canWritePeqHardware}
            isOtaLocked={consoleState.isOtaLocked}
            {isMobileFormFactor}
            onOpenManager={openQuickPeqManager}
            onApplyProfile={(profile) => void applyQuickPeqProfile(profile)}
            onEditInWorkbench={editQuickPeqInWorkbench}
          />
        </div>

        <SettingRow
          title={m.console.quickToggles.lrSwapTitle}
          infoTip={consoleState.supportsHidLrReverse
            ? m.console.quickToggles.lrSwapDescHid
            : m.console.quickToggles.lrSwapDescBle}
        >
          {#snippet icon()}
            <ArrowLeftRight class="h-4 w-4 text-accent-cyan" />
          {/snippet}
          {#snippet badge()}
            <PersistencePolicyControl
              switchId="lr_reverse"
              disabled={!consoleState.canReverseLr}
            />
            {#if consoleState.isOnline && !consoleState.supportsHidLrReverse}
              <span class="rounded-full border border-accent-amber/40 bg-accent-amber/10 px-2 py-0.5 text-[10px] text-accent-amber">
                {m.console.quickToggles.lrSwapBleOnlyBadge}
              </span>
            {/if}
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={consoleState.lrReverse}
              disabled={!consoleState.canReverseLr}
              label={m.console.quickToggles.lrSwapAriaLabel}
              onChange={() => void deviceStore.toggleLrReverse()}
            />
          {/snippet}
        </SettingRow>
      </div>
    </SectionCard>
  </div>
</PageContainer>

<QuickPeqManagerModal
  open={showQuickPeqManagerModal}
  initialTab={quickPeqModalInitialTab}
  onOpenChange={(next) => (showQuickPeqManagerModal = next)}
  onApplyProfile={(profile) => void applyQuickPeqProfile(profile)}
  onEditInWorkbench={editQuickPeqInWorkbench}
/>
