<script lang="ts">
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  ChevronDown,
  DownloadCloud,
  FileCheck2,
  FolderOpen,
  Info,
  Loader2,
  RefreshCw,
  VolumeX,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { FOT_CONSTANTS } from '../../lib/constants';
import { formatCommandError } from '../../lib/i18n';
import {
  formatFotPrecheckError,
  formatOtaDetectedProfileLabel,
} from '../../lib/i18n/ota-formatter';
import { deviceStore, otaStore } from '../../lib/stores';
import {
  deriveOtaTargetUpgradeNotice,
  firmwareTrackToOtaTarget,
  hasSameTrackFirmwareUpdate,
  isFirmwareVersionGreater,
  isLegacyV2VolumeDevice,
  OFFICIAL_BASELINE_VERSION,
  OTA_TARGET_PROFILE_IDS,
  type OtaTargetProfile,
  type PreparedFirmwareSource,
} from '../../lib/stores/ota.svelte';
import { useViewI18n } from '../../lib/view-active-context';
import { LiquidCardSelector, LiquidGlassSegment, SectionCard, StatusBanner } from '../ui';
import FirmwareOfflineBuilderPanel from './FirmwareOfflineBuilderPanel.svelte';
import FirmwareUpdateHighlightsCard from './FirmwareUpdateHighlightsCard.svelte';

type FirmwareSourceMode = 'auto' | 'import' | 'build';

interface Props {
  isOtaLocked: boolean;
  isMobileFormFactor: boolean;
  profileMismatch: boolean;
  detectedPatchProfile: OtaTargetProfile | null;
  onAlignTarget: () => void;
  onNextStep: () => void;
}

let {
  isOtaLocked,
  isMobileFormFactor,
  profileMismatch,
  detectedPatchProfile,
  onAlignTarget,
  onNextStep,
}: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

function inferSourceModeFromStore(source: PreparedFirmwareSource | null): FirmwareSourceMode {
  if (source === 'local_import') return 'import';
  if (source === 'local_build') return 'build';
  return 'auto';
}

let fotFileInput = $state<HTMLInputElement | null>(null);
let sourceMode = $state<FirmwareSourceMode>(inferSourceModeFromStore(otaStore.preparedSource));
let advancedOpen = $state(otaStore.xresSilentPack);

let resolvedPlatform = $derived(deviceStore.extendedPlatform);
let supportsBuild = $derived(resolvedPlatform.supportsOfflineFirmwareBuild);
let effectiveSourceMode = $derived<FirmwareSourceMode>(
  !supportsBuild && sourceMode === 'build' ? 'auto' : sourceMode,
);

let sourceModeItems = $derived<ReadonlyArray<{ id: FirmwareSourceMode }>>(
  supportsBuild
    ? [{ id: 'auto' }, { id: 'import' }, { id: 'build' }]
    : [{ id: 'auto' }, { id: 'import' }],
);

let targetProfiles = $derived(
  OTA_TARGET_PROFILE_IDS.map((profileId) => ({
    id: profileId,
    ...m.firmware.profiles[profileId],
  })),
);

let hasCachedBaseline = $derived(Boolean(otaStore.officialCacheStatus?.hasCachedBaseline));
let cachedBaselinePath = $derived(otaStore.officialCacheStatus?.cachedBaselinePath ?? null);
let isStockTarget = $derived(otaStore.selectedTarget === 'stock-1.2.5');
let controlsDisabled = $derived(
  isOtaLocked || otaStore.isPreparingOfficial || otaStore.isBuildingPatch,
);
let showAutoReadyCard = $derived(
  Boolean(otaStore.inspectedPatch?.valid) &&
    (otaStore.preparedSource === 'auto_cache' || otaStore.preparedSource === 'auto_download') &&
    !profileMismatch,
);
let showNewerDeviceStockBanner = $derived(
  deviceStore.snapshot.connected &&
    deviceStore.snapshot.firmwareTrack === 'Stock125' &&
    isFirmwareVersionGreater(deviceStore.snapshot.firmwareVersion, OFFICIAL_BASELINE_VERSION),
);
let installedTargetProfile = $derived(
  deviceStore.snapshot.connected
    ? firmwareTrackToOtaTarget(deviceStore.snapshot.firmwareTrack)
    : null,
);
let isLegacyV2Device = $derived(isLegacyV2VolumeDevice(deviceStore.snapshot));
let hasBundledSameTrackUpdate = $derived(
  !deviceStore.isPreviewMode && hasSameTrackFirmwareUpdate(deviceStore.snapshot),
);
let hasInstalledUpdateAvailable = $derived(isLegacyV2Device || hasBundledSameTrackUpdate);
let isUpToDateSameTrack = $derived(
  deviceStore.snapshot.connected &&
    deviceStore.snapshot.firmwareUpdate.state === 'up_to_date' &&
    installedTargetProfile === otaStore.selectedTarget &&
    !isStockTarget,
);
let currentTrackDisplayLabel = $derived(
  m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack].label,
);
let upgradeNoticeKind = $derived(
  deriveOtaTargetUpgradeNotice({
    connected: deviceStore.snapshot.connected,
    firmwareTrack: deviceStore.snapshot.firmwareTrack,
    firmwareVersion: deviceStore.snapshot.firmwareVersion,
    masterVolumeMax: deviceStore.snapshot.masterVolumeMax,
    selectedTarget: otaStore.selectedTarget,
  }),
);
let isSameTrackStock = $derived(upgradeNoticeKind === 'same_track_stock_reflash');
let legacyVolumeInlineNote = $derived(
  upgradeNoticeKind === 'legacy_v2_upgrade'
    ? m.firmware.upgradeHint.legacyV2Body(currentTrackDisplayLabel, otaStore.selectedTarget)
    : null,
);
let fotErrorMessage = $derived(
  otaStore.fotCheck?.errorCode
    ? formatFotPrecheckError(
        otaStore.fotCheck.errorCode,
        otaStore.fotCheck.sizeBytes,
        m,
        (n) => viewI18n.formatNumber(n),
        otaStore.fotCheck.actualProductId,
      )
    : null,
);
let otaCommandErrorMessage = $derived(
  otaStore.lastError ? formatCommandError(otaStore.lastError, m, viewI18n.locale) : null,
);
let autoPrimaryLabel = $derived.by(() => {
  if (otaStore.isPreparingOfficial) return m.firmware.autoFetch.actionPreparing;
  if (isStockTarget) return m.firmware.autoFetch.actionDownloadStock;
  return hasCachedBaseline
    ? m.firmware.autoFetch.actionBuildCached(otaStore.selectedTarget)
    : m.firmware.autoFetch.actionBuildFresh(otaStore.selectedTarget);
});
let step1Ready = $derived(otaStore.fotValidated);
let canGoNext = $derived(step1Ready && !isOtaLocked && !profileMismatch);

onMount(() => {
  void otaStore.refreshOfficialCacheStatus();
});

async function handleAutoPrepare(options?: {
  forceRedownload?: boolean;
  preferLatestStock?: boolean;
}): Promise<void> {
  if (controlsDisabled) return;
  await otaStore.prepareOfficialFirmware(options);
}

async function openFotPicker(): Promise<void> {
  if (controlsDisabled) return;
  const outcome = await otaStore.pickAndInspectFot(m.firmware.builder.pickImageTitle);
  if (outcome === 'use_file_input') {
    fotFileInput?.click();
  }
}

async function handleFotFileChange(event: Event): Promise<void> {
  if (controlsDisabled) return;
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  await otaStore.inspectFotFile(file);
  input.value = '';
}

function switchToImportMode(): void {
  sourceMode = 'import';
}

async function handleOneClickPrepareSameTrack(target: OtaTargetProfile): Promise<void> {
  if (controlsDisabled) return;
  if (target === 'stock-1.2.5') {
    otaStore.selectRollbackStock125();
  } else {
    otaStore.selectTarget(target);
  }
  sourceMode = 'auto';
  await otaStore.prepareOfficialFirmware();
}
</script>

<SectionCard headingLevel="h2" title={m.firmware.step1.title} testId="firmware-step-1" class="space-y-4">
  {#snippet icon()}
    <FileCheck2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
  {/snippet}

  {#if otaStore.hasNewerOfficialVersion && otaStore.latestOfficialVersion}
    <StatusBanner
      variant="info"
      compact
      title={m.firmware.autoFetch.newerOfficialTitle(otaStore.latestOfficialVersion)}
      testId="firmware-newer-official-banner"
    >
      {#snippet icon()}
        <Info class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      <p>{m.firmware.autoFetch.newerOfficialBody}</p>
    </StatusBanner>
  {/if}

  {#if showNewerDeviceStockBanner && deviceStore.snapshot.firmwareVersion}
    <StatusBanner
      variant="info"
      compact
      title={m.firmware.autoFetch.newerDeviceStockTitle(deviceStore.snapshot.firmwareVersion)}
      testId="firmware-newer-device-stock-banner"
    >
      {#snippet icon()}
        <Info class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      <p>{m.firmware.autoFetch.newerDeviceStockBody}</p>
    </StatusBanner>
  {/if}

  <LiquidCardSelector
    items={targetProfiles}
    value={otaStore.selectedTarget}
    disabled={controlsDisabled}
    accent="amber"
    columnsClass="grid-cols-1 sm:grid-cols-2 lg:grid-cols-4"
    cardClass="items-start rounded-[var(--studio-radius-inner)] p-3 text-left"
    ariaLabel={m.firmware.currentVersionLabel}
    slotName="firmware-target-tracks"
    onSelect={(_, profile) => {
      if (profile.id === 'stock-1.2.5') {
        otaStore.selectRollbackStock125();
      } else {
        otaStore.selectTarget(profile.id);
      }
    }}
  >
    {#snippet renderItem(profile, selected, itemDisabled)}
      <div class="mb-1.5 flex w-full items-center justify-between gap-2">
        <span class={`truncate text-xs font-bold ${itemDisabled ? 'text-studio-disabled' : 'text-studio-ink'}`}>
          {profile.title}
        </span>
        <div class="flex shrink-0 items-center gap-1">
          {#if hasInstalledUpdateAvailable && installedTargetProfile === profile.id}
            <span
              data-testid="firmware-track-update-badge"
              class="rounded-full border border-accent-amber/50 bg-accent-amber/15 px-1.5 py-0.5 text-[10px] font-semibold text-accent-amber whitespace-nowrap"
            >
              {m.firmware.upgradeHint.updateAvailableBadge}
            </span>
          {/if}
          <span
            class={`rounded-full border px-2 py-0.5 text-[10px] font-medium whitespace-nowrap ${
              itemDisabled
                ? 'border-studio-border-soft bg-studio-bg/60 text-studio-disabled'
                : selected
                  ? 'border-accent-amber/45 bg-accent-amber/15 text-accent-amber'
                  : 'border-[var(--studio-card-border)] bg-studio-bg text-accent-cyan'
            }`}
          >
            {profile.badge}
          </span>
        </div>
      </div>
      <p
        class={`text-[11px] leading-snug ${
          itemDisabled ? 'text-studio-disabled' : 'text-studio-muted'
        }`}
      >
        {profile.summary}
      </p>
    {/snippet}
  </LiquidCardSelector>

  {#if upgradeNoticeKind === 'legacy_v2_upgrade' && !hasBundledSameTrackUpdate}
    <StatusBanner
      variant="warning"
      compact
      title={m.firmware.upgradeHint.legacyV2Title(otaStore.selectedTarget)}
      testId="firmware-legacy-v2-upgrade-banner"
    >
      {#snippet icon()}
        <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}
      <p class="text-studio-ink">
        {m.firmware.upgradeHint.legacyV2Body(currentTrackDisplayLabel, otaStore.selectedTarget)}
      </p>
    </StatusBanner>
  {/if}

  <FirmwareUpdateHighlightsCard
    {controlsDisabled}
    {isMobileFormFactor}
    legacyVolumeNote={hasBundledSameTrackUpdate ? legacyVolumeInlineNote : null}
    onOneClickPrepareSameTrack={(target) => void handleOneClickPrepareSameTrack(target)}
  />

  <div class={supportsBuild ? 'w-full max-w-md' : 'w-full max-w-xs'} data-testid="firmware-source-mode">
    <LiquidGlassSegment
      items={sourceModeItems}
      value={effectiveSourceMode}
      layout="equal"
      role="tablist"
      ariaLabel={m.firmware.step1.title}
      slotName="firmware-source-mode"
      accent="cyan"
      disabled={controlsDisabled}
      trackClass="gap-1 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
      itemClass={isMobileFormFactor
        ? 'flex min-h-[44px] items-center justify-center rounded-full px-3 py-2 text-xs font-medium'
        : 'flex items-center justify-center rounded-full px-3 py-1.5 text-xs font-medium'}
      onChange={(next) => (sourceMode = next)}
    >
      {#snippet item({ item: entry, active })}
        <span class={`truncate ${active ? 'text-accent-cyan' : 'text-studio-muted'}`}>
          {entry.id === 'auto'
            ? m.firmware.flow.sourceAutoTab
            : entry.id === 'import'
              ? m.firmware.flow.sourceImportTab
              : m.firmware.flow.sourceBuildTab}
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </div>

  <input
    bind:this={fotFileInput}
    type="file"
    accept=".fot,.bin"
    onchange={handleFotFileChange}
    class="hidden"
  />

  {#if effectiveSourceMode === 'auto'}
    <div
      data-testid="firmware-auto-fetch-panel"
      class="space-y-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-4 text-xs"
    >
      <p class="leading-relaxed text-studio-ink">
        {isStockTarget
          ? m.firmware.autoFetch.descriptionStock
          : m.firmware.autoFetch.descriptionPatch(otaStore.selectedTarget)}
      </p>

      {#if hasCachedBaseline && !isStockTarget}
        <p class="text-[11px] text-accent-emerald">
          {m.firmware.autoFetch.cachedHint(otaStore.officialCacheStatus?.baselineVersion ?? OFFICIAL_BASELINE_VERSION)}
        </p>
      {/if}

      {#if isUpToDateSameTrack}
        <p
          data-testid="firmware-same-track-inline-note"
          class="text-[11px] leading-relaxed text-studio-muted"
        >
          {m.firmware.bundledStatus.sameTrackUpToDateInlineNote(otaStore.selectedTarget)}
        </p>
      {:else if isSameTrackStock}
        <p
          data-testid="firmware-same-track-inline-note"
          class="text-[11px] leading-relaxed text-studio-muted"
        >
          {m.firmware.bundledStatus.sameTrackStockInlineNote}
        </p>
      {/if}

      <div class="flex flex-wrap items-center justify-end gap-2">
        {#if hasCachedBaseline}
          <button
            type="button"
            data-testid="firmware-auto-redownload-btn"
            disabled={controlsDisabled}
            onclick={() => void handleAutoPrepare({ forceRedownload: true })}
            class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
              isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
            }`}
          >
            <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" />
            <span>
              {isStockTarget
                ? m.firmware.autoFetch.actionCheckUpdates
                : m.firmware.autoFetch.actionRedownload}
            </span>
          </button>
        {/if}

        {#if isStockTarget && otaStore.hasNewerOfficialVersion && otaStore.latestOfficialVersion}
          <button
            type="button"
            data-testid="firmware-auto-latest-stock-btn"
            disabled={controlsDisabled}
            onclick={() => void handleAutoPrepare({ preferLatestStock: true })}
            class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
              isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
            }`}
          >
            <DownloadCloud class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{m.firmware.autoFetch.actionDownloadLatestStock(otaStore.latestOfficialVersion)}</span>
          </button>
        {/if}

        <button
          type="button"
          data-testid="firmware-auto-prepare-btn"
          disabled={controlsDisabled}
          onclick={() => void handleAutoPrepare()}
          class={`studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 text-xs font-semibold text-studio-on-accent ${
            isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-2'
          }`}
        >
          {#if otaStore.isPreparingOfficial}
            <Loader2 class="h-3.5 w-3.5 animate-spin" />
          {:else}
            <DownloadCloud class="h-3.5 w-3.5" />
          {/if}
          <span>{autoPrimaryLabel}</span>
        </button>
      </div>

      {#if showAutoReadyCard && otaStore.inspectedPatch}
        <div
          data-testid="firmware-auto-ready-card"
          class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-control)] border border-accent-emerald/45 bg-accent-emerald/10 px-3.5 py-2.5"
        >
          <div class="min-w-0 space-y-0.5">
            <div class="flex flex-wrap items-center gap-2">
              <CheckCircle2 class="h-4 w-4 shrink-0 text-accent-emerald" />
              <span class="font-semibold text-accent-emerald">{m.firmware.autoFetch.readyTitle}</span>
              <span class="rounded-full border border-accent-emerald/35 bg-studio-panel px-2 py-0.5 text-[10px] font-medium text-accent-emerald">
                {otaStore.preparedSource === 'auto_cache'
                  ? m.firmware.autoFetch.readyFromCache
                  : m.firmware.autoFetch.readyFromDownload}
              </span>
            </div>
            <p class="break-all font-mono text-[11px] text-studio-ink tabular-nums">
              {m.firmware.autoFetch.readyMeta(
                otaStore.inspectedPatch.fileName,
                viewI18n.formatNumber(otaStore.inspectedPatch.sizeBytes),
              )}
            </p>
          </div>
        </div>
      {/if}

      {#if !isStockTarget}
        <div class="rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-panel/60">
          <button
            type="button"
            data-testid="firmware-auto-advanced-toggle"
            aria-expanded={advancedOpen}
            aria-controls="firmware-auto-advanced-panel"
            onclick={() => (advancedOpen = !advancedOpen)}
            class="studio-focus-ring flex w-full cursor-pointer items-center justify-between gap-2 rounded-[var(--studio-radius-control)] px-3 py-2 text-left text-[11px] font-medium text-studio-muted transition-colors duration-150 hover:text-studio-ink"
          >
            <span class="flex min-w-0 items-center gap-2">
              <span class="truncate">{m.firmware.builder.advancedBuildOptionsTitle}</span>
              {#if otaStore.xresSilentPack}
                <span class="inline-flex shrink-0 items-center gap-1 rounded-full border border-accent-amber/40 bg-accent-amber/15 px-2 py-0.5 text-[10px] font-medium text-accent-amber">
                  <VolumeX class="h-3 w-3" />
                  <span>{m.firmware.builder.silentPackTitle}</span>
                </span>
              {/if}
            </span>
            <ChevronDown
              class={`h-3.5 w-3.5 shrink-0 text-studio-subtle transition-transform duration-150 ${
                advancedOpen ? 'rotate-180 text-studio-ink' : ''
              }`}
              aria-hidden="true"
            />
          </button>

          {#if advancedOpen}
            <div
              id="firmware-auto-advanced-panel"
              data-testid="firmware-auto-advanced-panel"
              class="space-y-2 border-t border-studio-border-soft px-3 py-2.5"
            >
              <label class="flex cursor-pointer items-start gap-2 text-xs text-studio-ink">
                <input
                  type="checkbox"
                  disabled={controlsDisabled}
                  bind:checked={otaStore.xresSilentPack}
                  class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--color-accent-amber)]"
                />
                <span class="min-w-0 space-y-0.5">
                  <span class="flex items-center gap-1.5 font-medium">
                    <VolumeX class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
                    <span>{m.firmware.builder.silentPackTitle}</span>
                  </span>
                  <span class="block text-[11px] leading-relaxed text-studio-muted">
                    {m.firmware.builder.silentPackDesc}
                  </span>
                </span>
              </label>
              <p class="pl-6 text-[11px] leading-relaxed text-studio-muted">
                {m.firmware.builder.advancedBuildOptionsHint}
              </p>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {:else if effectiveSourceMode === 'import'}
    <div class="space-y-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5 text-xs">
      <div class="flex flex-wrap items-center justify-between gap-2.5">
        {#if otaStore.fotCheck}
          <div class="min-w-0 flex-1 space-y-1">
            <div class="flex flex-wrap items-center gap-2">
              <span class="truncate font-mono text-studio-ink tabular-nums">
                {otaStore.fotCheck.fileName} ({viewI18n.formatNumber(otaStore.fotCheck.sizeBytes)} B)
              </span>
              <span
                class={`rounded-full border px-2 py-0.5 font-mono text-[10px] font-semibold ${
                  otaStore.fotCheck.valid
                    ? 'border-accent-emerald/45 bg-accent-emerald/15 text-accent-emerald'
                    : 'border-accent-rose/45 bg-accent-rose/15 text-accent-rose'
                }`}
              >
                {otaStore.fotCheck.valid
                  ? m.firmware.step1.passedBadge
                  : m.firmware.step1.rejectedBadge}
              </span>
            </div>
            {#if otaStore.inspectedPatch}
              <p class="font-mono text-[11px] text-accent-cyan tabular-nums">
                {m.firmware.builder.verifiedMeta(
                  formatOtaDetectedProfileLabel(
                    otaStore.inspectedPatch.detectedProfile,
                    otaStore.selectedTarget,
                    otaStore.preparedBaselineVersion,
                    m,
                  ),
                  viewI18n.formatNumber(otaStore.inspectedPatch.sizeBytes),
                  otaStore.inspectedPatch.romProductId,
                  otaStore.inspectedPatch.bootTag,
                )}
              </p>
            {/if}
          </div>
        {:else}
          <p class="min-w-0 flex-1 text-studio-muted">
            {m.firmware.step1.emptyPrompt(
              viewI18n.formatNumber(FOT_CONSTANTS.EXPECTED_SIZE),
              viewI18n.formatNumber(FOT_CONSTANTS.BLOCKS),
            )}
          </p>
        {/if}

        <button
          type="button"
          disabled={controlsDisabled}
          onclick={() => void openFotPicker()}
          class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
            isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
          }`}
        >
          <FolderOpen class="h-3.5 w-3.5 text-accent-cyan" />
          <span>{m.firmware.step1.chooseFileButton}</span>
        </button>
      </div>

      {#if fotErrorMessage}
        <p class="text-accent-rose">{fotErrorMessage}</p>
      {/if}
    </div>
  {:else}
    <FirmwareOfflineBuilderPanel {controlsDisabled} {isStockTarget} {cachedBaselinePath} />
  {/if}

  {#if profileMismatch && detectedPatchProfile}
    <StatusBanner
      variant="warning"
      compact
      title={m.firmware.flow.profileMismatchTitle}
      testId="firmware-profile-mismatch-banner"
    >
      {#snippet icon()}
        <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}
      <p>{m.firmware.flow.profileMismatchBody(otaStore.selectedTarget, detectedPatchProfile)}</p>
      {#snippet action()}
        <button
          type="button"
          disabled={isOtaLocked}
          onclick={onAlignTarget}
          class="studio-btn-primary studio-focus-ring shrink-0 rounded-full bg-accent-amber px-3 py-1 text-[11px] font-semibold text-studio-on-accent"
        >
          {m.firmware.flow.alignTargetButton(detectedPatchProfile)}
        </button>
      {/snippet}
    </StatusBanner>
  {/if}

  {#if otaCommandErrorMessage}
    <StatusBanner
      variant="danger"
      compact
      title={effectiveSourceMode === 'auto' ? m.firmware.autoFetch.errorTitle : undefined}
      testId="firmware-prepare-error-card"
    >
      {#snippet icon()}
        <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
      {/snippet}
      <p class="break-words text-accent-rose">{otaCommandErrorMessage}</p>
      {#snippet action()}
        {#if effectiveSourceMode === 'auto'}
          <button
            type="button"
            disabled={controlsDisabled}
            onclick={switchToImportMode}
            class="studio-btn-secondary studio-focus-ring shrink-0 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3 py-1 text-[11px] font-medium text-studio-ink hover:bg-studio-elevated"
          >
            {m.firmware.autoFetch.switchToImportButton}
          </button>
        {/if}
      {/snippet}
    </StatusBanner>
  {/if}

  {#if !isStockTarget}
    <p
      role="note"
      data-testid="firmware-step1-risk-notice"
      class="flex items-start gap-2 text-[11px] leading-relaxed text-studio-muted"
    >
      <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber/80" aria-hidden="true" />
      <span class="min-w-0">{m.firmware.riskNotice.step1Summary}</span>
    </p>
  {/if}

  {#if !isMobileFormFactor}
    <div class="flex justify-end border-t border-studio-border-soft pt-3">
      <button
        type="button"
        data-testid="firmware-next-step2-btn"
        disabled={!canGoNext}
        onclick={onNextStep}
        class="studio-btn-primary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
      >
        <span>{m.firmware.flow.nextToPreflight}</span>
        <ArrowRight class="h-3.5 w-3.5" />
      </button>
    </div>
  {/if}
</SectionCard>
