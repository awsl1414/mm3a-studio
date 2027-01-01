<script lang="ts">
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Clock,
  Cpu,
  FileCheck2,
  FolderOpen,
  Hammer,
  Loader2,
  ShieldAlert,
  ShieldCheck,
  UploadCloud,
  VolumeX,
  XCircle,
} from '@lucide/svelte';
import { FOT_CONSTANTS } from '../lib/constants';
import { formatCommandError } from '../lib/i18n';
import {
  formatFotPrecheckError,
  formatOtaCompletedBanner,
  formatOtaPreflightCheckDetail,
  formatOtaStatusNotice,
} from '../lib/i18n/ota-formatter';
import { deviceStore, otaStore } from '../lib/stores';
import { OTA_TARGET_PROFILE_IDS } from '../lib/stores/ota.svelte';
import { useViewI18n } from '../lib/view-active-context';
import {
  LiquidCardSelector,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  StatusBanner,
} from './ui';

type WizardStep = 1 | 2 | 3;
type FirmwareSourceMode = 'import' | 'build';

const SOURCE_MODE_ITEMS: ReadonlyArray<{ id: FirmwareSourceMode }> = [
  { id: 'import' },
  { id: 'build' },
];

let fotFileInput = $state<HTMLInputElement | null>(null);
let activeStep = $state<WizardStep>(1);
let sourceMode = $state<FirmwareSourceMode>('import');

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let resolvedPlatform = $derived(deviceStore.extendedPlatform);
let isMobileFormFactor = $derived(resolvedPlatform.formFactor === 'mobile');
let isOtaLocked = $derived(
  otaStore.isOtaActive || otaStore.isFlashing || otaStore.isPostCommitHolding,
);
let remainingSafetyChecks = $derived(
  Math.max(0, m.firmware.step2.safetySteps.length - otaStore.checkedCount),
);
let step1Ready = $derived(otaStore.fotValidated);
let step2Ready = $derived(Boolean(otaStore.preflight?.ready));
let step3Ready = $derived(remainingSafetyChecks === 0);
let detectedPatchProfile = $derived(
  otaStore.inspectedPatch?.valid && otaStore.inspectedPatch.detectedProfile !== 'unknown'
    ? otaStore.inspectedPatch.detectedProfile
    : null,
);
let profileMismatch = $derived(
  detectedPatchProfile !== null && detectedPatchProfile !== otaStore.selectedTarget,
);

function alignTargetToDetectedProfile(): void {
  if (!detectedPatchProfile) return;
  if (detectedPatchProfile === 'stock-1.2.5') {
    otaStore.selectRollbackStock125();
  } else {
    otaStore.selectTarget(detectedPatchProfile);
  }
}

// OTA 启动或进入保连倒计时时自动聚焦至 Step 3
$effect(() => {
  if (isOtaLocked) {
    activeStep = 3;
  }
});

let targetProfiles = $derived(
  OTA_TARGET_PROFILE_IDS.map((profileId) => ({
    id: profileId,
    ...m.firmware.profiles[profileId],
  })),
);

let trackCopy = $derived(m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack]);
let displayedFirmwareVersion = $derived(
  deviceStore.snapshot.connected && deviceStore.snapshot.firmwareVersion
    ? deviceStore.snapshot.firmwareVersion
    : m.common.connection.disconnected,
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
let statusMessage = $derived(
  otaStore.statusNotice
    ? formatOtaStatusNotice(otaStore.statusNotice, m, (n) => viewI18n.formatNumber(n))
    : null,
);
let completedBannerMessage = $derived(formatOtaCompletedBanner(otaStore.sourceTrack, m));
let showProgressCard = $derived(
  otaStore.otaProgress.blocksSent > 0 ||
    otaStore.isOtaActive ||
    otaStore.isPostCommitHolding ||
    otaStore.otaProgress.phase === 'completed' ||
    otaStore.otaProgress.phase === 'failed' ||
    otaStore.otaProgress.phase === 'preview_simulated',
);

let step1SummaryText = $derived.by(() => {
  if (otaStore.inspectedPatch) {
    return m.firmware.builder.verifiedMeta(
      otaStore.inspectedPatch.detectedProfile,
      viewI18n.formatNumber(otaStore.inspectedPatch.sizeBytes),
      otaStore.inspectedPatch.romProductId,
      otaStore.inspectedPatch.bootTag,
    );
  }
  if (otaStore.fotCheck?.valid) {
    return `${otaStore.fotCheck.fileName} · ${viewI18n.formatNumber(otaStore.fotCheck.sizeBytes)} B`;
  }
  return `${otaStore.selectedTarget} · ${m.firmware.flow.summaryNotReady}`;
});

let step2SummaryText = $derived(
  otaStore.preflight
    ? otaStore.preflight.ready
      ? m.firmware.preflight.passedBadge
      : m.firmware.preflight.blockedBadge
    : m.firmware.flow.summaryPreflightPending,
);

let showStep1 = $derived(isMobileFormFactor || activeStep === 1);
let showStep2 = $derived(activeStep === 2);
let showStep3 = $derived(isMobileFormFactor || activeStep === 3);

function selectStep(step: WizardStep): void {
  if (isOtaLocked) return;
  activeStep = step;
}

async function handleBrowseBaselineFot(): Promise<void> {
  if (isOtaLocked) return;
  await otaStore.pickBaselineFot(m.firmware.builder.pickBaselineTitle);
}

async function openFotPicker(): Promise<void> {
  if (isOtaLocked) return;
  const outcome = await otaStore.pickAndInspectFot(m.firmware.builder.pickImageTitle);
  if (outcome === 'use_file_input') {
    fotFileInput?.click();
  }
}

async function handleFotFileChange(event: Event): Promise<void> {
  if (isOtaLocked) return;
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  await otaStore.inspectFotFile(file);
  input.value = '';
}

async function handleBuildOfflinePatch(): Promise<void> {
  if (isOtaLocked || otaStore.selectedTarget === 'stock-1.2.5') return;
  await otaStore.buildOfflinePatch(
    otaStore.selectedTarget,
    otaStore.baselineFotPath,
    otaStore.xresSilentPack,
  );
}

async function handleInspectPath(): Promise<void> {
  if (isOtaLocked || !otaStore.baselineFotPath.trim()) return;
  await otaStore.inspectFotPath(otaStore.baselineFotPath);
}

async function handleRunPreflight(): Promise<void> {
  if (isOtaLocked) return;
  await otaStore.runPreflight();
}

async function handleStartOta(): Promise<void> {
  if (!otaStore.canStartFlash) return;
  const sourceTrack = deviceStore.snapshot.connected ? deviceStore.snapshot.firmwareTrack : null;
  await otaStore.startBleFf15Ota(undefined, sourceTrack);
}
</script>

<PageContainer>
  <!-- 顶部当前固件状态 + 精简无线升级提醒 + 3 步水平向导进度条 -->
  <SectionCard class="space-y-3.5">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-3">
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-[var(--studio-radius-inner)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
          <Cpu class="h-4.5 w-4.5" />
        </div>
        <div>
          <div class="flex items-center gap-2">
            <span class="text-xs text-studio-muted">{m.firmware.currentVersionLabel}</span>
            {#if deviceStore.isOnline}
              <span class="font-mono text-[11px] text-studio-subtle">
                {m.firmware.versionLine(displayedFirmwareVersion)}
              </span>
            {/if}
          </div>
          <h2 class="text-sm font-bold text-studio-ink">
            {deviceStore.isOnline ? trackCopy.label : m.common.firmwareBadge.offlineLabel}
          </h2>
        </div>
      </div>

      <StatusBanner variant="danger" compact>
        {#snippet icon()}
          <ShieldAlert class="mt-0.5 h-3.5 w-3.5 text-accent-rose" />
        {/snippet}
        <span class="text-accent-rose">{m.firmware.bleOnlyWarningBanner}</span>
      </StatusBanner>
    </div>

    <div
      data-testid="firmware-wizard-stepper"
      class="grid grid-cols-1 gap-2 border-t border-studio-border-soft pt-3 sm:grid-cols-3"
    >
      {#each ([1, 2, 3] as const) as stepNum (stepNum)}
        <button
          type="button"
          data-wizard-step={stepNum}
          data-active={activeStep === stepNum ? '1' : '0'}
          disabled={isOtaLocked}
          onclick={() => selectStep(stepNum)}
          class={`studio-focus-ring flex cursor-pointer items-center gap-2 rounded-[var(--studio-radius-inner)] border px-3 py-2 text-left text-xs font-medium transition-colors ${
            activeStep === stepNum
              ? 'border-accent-amber/55 bg-accent-amber/12 text-studio-ink'
              : (stepNum === 1 && step1Ready) ||
                  (stepNum === 2 && step2Ready) ||
                  (stepNum === 3 && step3Ready)
                ? 'border-accent-emerald/40 bg-accent-emerald/10 text-accent-emerald hover:bg-accent-emerald/15'
                : 'border-transparent bg-studio-surface text-studio-muted hover:text-studio-ink'
          }`}
        >
          <span
            class={`inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-full font-mono text-[10px] font-bold ${
              (stepNum === 1 && step1Ready) ||
              (stepNum === 2 && step2Ready) ||
              (stepNum === 3 && step3Ready)
                ? 'bg-accent-emerald/20 text-accent-emerald'
                : activeStep === stepNum
                  ? 'bg-accent-amber/20 text-accent-amber'
                  : 'bg-studio-bg text-studio-subtle'
            }`}
          >
            {#if (stepNum === 1 && step1Ready) || (stepNum === 2 && step2Ready) || (stepNum === 3 && step3Ready)}
              <CheckCircle2 class="h-3.5 w-3.5" />
            {:else}
              {stepNum}
            {/if}
          </span>
          <span class="min-w-0 flex-1 truncate">
            {stepNum === 1
              ? m.firmware.flow.step1Short
              : stepNum === 2
                ? m.firmware.flow.step2Short
                : m.firmware.flow.step3Short}
          </span>
        </button>
      {/each}
    </div>
  </SectionCard>

  <!-- 已完成/折叠步骤的一行摘要条（桌面聚焦模式下可随时点击回改） -->
  {#if !isMobileFormFactor && activeStep > 1}
    <button
      type="button"
      disabled={isOtaLocked}
      onclick={() => selectStep(1)}
      class="studio-focus-ring flex w-full cursor-pointer items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-panel px-4 py-2.5 text-left text-xs transition-colors hover:bg-studio-surface"
    >
      <span class="flex min-w-0 items-center gap-2">
        {#if step1Ready}
          <CheckCircle2 class="h-3.5 w-3.5 shrink-0 text-accent-emerald" />
        {:else}
          <AlertTriangle class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
        {/if}
        <span class="font-semibold text-studio-ink">1. {m.firmware.flow.step1Short}</span>
        <span class="truncate font-mono text-[11px] text-studio-muted">{step1SummaryText}</span>
      </span>
      <span class="shrink-0 text-[11px] font-medium text-accent-cyan">
        {m.firmware.flow.editStep}
      </span>
    </button>
  {/if}

  {#if !isMobileFormFactor && activeStep === 3}
    <button
      type="button"
      disabled={isOtaLocked}
      onclick={() => selectStep(2)}
      class="studio-focus-ring flex w-full cursor-pointer items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-panel px-4 py-2.5 text-left text-xs transition-colors hover:bg-studio-surface"
    >
      <span class="flex min-w-0 items-center gap-2">
        {#if step2Ready}
          <CheckCircle2 class="h-3.5 w-3.5 shrink-0 text-accent-emerald" />
        {:else}
          <AlertTriangle class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
        {/if}
        <span class="font-semibold text-studio-ink">2. {m.firmware.flow.step2Short}</span>
        <span class="truncate text-[11px] text-studio-muted">{step2SummaryText}</span>
      </span>
      <span class="shrink-0 text-[11px] font-medium text-accent-cyan">
        {m.firmware.flow.editStep}
      </span>
    </button>
  {/if}

  <!-- Step 1: 准备固件（统一目标轨道卡片 + 导入/离线构建分段切换） -->
  {#if showStep1}
    <SectionCard headingLevel="h2" title={m.firmware.step1.title} testId="firmware-step-1" class="space-y-4">
      {#snippet icon()}
        <FileCheck2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}

      <LiquidCardSelector
        items={targetProfiles}
        value={otaStore.selectedTarget}
        disabled={isOtaLocked}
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
            <span class={`text-xs font-bold ${itemDisabled ? 'text-studio-disabled' : 'text-studio-ink'}`}>
              {profile.title}
            </span>
            <span
              class={`rounded-full border px-2 py-0.5 text-[10px] font-medium ${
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
          <p
            class={`text-[11px] leading-snug ${
              itemDisabled ? 'text-studio-disabled' : 'text-studio-muted'
            }`}
          >
            {profile.summary}
          </p>
        {/snippet}
      </LiquidCardSelector>

      {#if resolvedPlatform.supportsOfflineFirmwareBuild}
        <div class="w-full max-w-xs" data-testid="firmware-source-mode">
          <LiquidGlassSegment
            items={SOURCE_MODE_ITEMS}
            value={sourceMode}
            layout="equal"
            role="tablist"
            ariaLabel={m.firmware.step1.title}
            slotName="firmware-source-mode"
            accent="cyan"
            disabled={isOtaLocked}
            trackClass="gap-1 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
            itemClass="flex items-center justify-center rounded-full px-3 py-1.5 text-xs font-medium"
            onChange={(next) => (sourceMode = next)}
          >
            {#snippet item({ item: entry, active })}
              <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
                {entry.id === 'import'
                  ? m.firmware.flow.sourceImportTab
                  : m.firmware.flow.sourceBuildTab}
              </span>
            {/snippet}
          </LiquidGlassSegment>
        </div>
      {/if}

      <input
        bind:this={fotFileInput}
        type="file"
        accept=".fot,.bin"
        onchange={handleFotFileChange}
        class="hidden"
      />

      {#if !resolvedPlatform.supportsOfflineFirmwareBuild || sourceMode === 'import'}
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
                      otaStore.inspectedPatch.detectedProfile,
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
              disabled={isOtaLocked}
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
        <div
          data-testid="firmware-offline-builder"
          class="space-y-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5"
        >
          {#if otaStore.selectedTarget === 'stock-1.2.5'}
            <p class="text-xs text-studio-muted">{m.firmware.flow.rollbackBuildHint}</p>
          {/if}

          <div>
            <label for="baseline-fot-path" class="mb-1 block text-xs text-studio-muted">
              {m.firmware.builder.baselinePathLabel}
            </label>
            <div class="flex items-center gap-2">
              <input
                id="baseline-fot-path"
                type="text"
                disabled={isOtaLocked}
                bind:value={otaStore.baselineFotPath}
                placeholder={m.firmware.builder.baselinePathPlaceholder}
                class="studio-focus-ring studio-disabled-input min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
              />
              <button
                type="button"
                disabled={isOtaLocked}
                onclick={() => void handleBrowseBaselineFot()}
                class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
              >
                <FolderOpen class="h-3.5 w-3.5 text-accent-cyan" />
                <span>{m.firmware.builder.browseButton}</span>
              </button>
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-3">
            {#if otaStore.selectedTarget !== 'stock-1.2.5'}
              <label class="flex cursor-pointer items-center gap-2 text-xs text-studio-ink">
                <input
                  type="checkbox"
                  disabled={isOtaLocked}
                  bind:checked={otaStore.xresSilentPack}
                  class="h-4 w-4 accent-[var(--color-accent-amber)]"
                />
                <VolumeX class="h-3.5 w-3.5 text-accent-amber" />
                <span class="font-medium">{m.firmware.builder.silentPackTitle}</span>
                <span class="text-[11px] text-studio-muted">· {m.firmware.builder.silentPackDesc}</span>
              </label>
            {:else}
              <span></span>
            {/if}

            <div class="flex items-center gap-2">
              <button
                type="button"
                disabled={isOtaLocked || !otaStore.baselineFotPath.trim()}
                onclick={() => void handleInspectPath()}
                class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
              >
                <FileCheck2 class="h-3.5 w-3.5 text-accent-cyan" />
                <span>{m.firmware.builder.inspectPathButton}</span>
              </button>

              {#if otaStore.selectedTarget !== 'stock-1.2.5'}
                <button
                  type="button"
                  disabled={isOtaLocked || otaStore.isBuildingPatch || !otaStore.baselineFotPath.trim()}
                  onclick={() => void handleBuildOfflinePatch()}
                  class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
                >
                  <Hammer class="h-3.5 w-3.5" />
                  <span>
                    {otaStore.isBuildingPatch
                      ? m.firmware.builder.buildingButton
                      : m.firmware.builder.buildButton(otaStore.selectedTarget)}
                  </span>
                </button>
              {/if}
            </div>
          </div>

          {#if otaStore.inspectedPatch}
            <p class="font-mono text-[11px] text-accent-cyan tabular-nums">
              {m.firmware.builder.verifiedMeta(
                otaStore.inspectedPatch.detectedProfile,
                viewI18n.formatNumber(otaStore.inspectedPatch.sizeBytes),
                otaStore.inspectedPatch.romProductId,
                otaStore.inspectedPatch.bootTag,
              )}
            </p>
          {/if}
        </div>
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
              onclick={alignTargetToDetectedProfile}
              class="studio-btn-primary studio-focus-ring shrink-0 rounded-full bg-accent-amber px-3 py-1 text-[11px] font-semibold text-studio-on-accent"
            >
              {m.firmware.flow.alignTargetButton(detectedPatchProfile)}
            </button>
          {/snippet}
        </StatusBanner>
      {/if}

      {#if otaCommandErrorMessage}
        <p class="rounded-[var(--studio-radius-control)] border border-accent-rose/45 bg-accent-rose/10 px-2.5 py-1.5 text-xs text-accent-rose">
          {otaCommandErrorMessage}
        </p>
      {/if}

      {#if !isMobileFormFactor}
        <div class="flex justify-end border-t border-studio-border-soft pt-3">
          <button
            type="button"
            data-testid="firmware-next-step2-btn"
            onclick={() => selectStep(2)}
            class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
          >
            <span>{m.firmware.flow.nextToPreflight}</span>
            <ArrowRight class="h-3.5 w-3.5" />
          </button>
        </div>
      {/if}
    </SectionCard>
  {/if}

  <!-- Step 2: 连接预检 -->
  {#if showStep2}
    <SectionCard headingLevel="h2" title={m.firmware.flow.step2Short} testId="firmware-step-2" class="space-y-3.5">
      {#snippet icon()}
        <ShieldCheck class="mt-0.5 h-4 w-4 text-accent-emerald" />
      {/snippet}

      {#snippet headerRight()}
        <button
          type="button"
          data-testid="firmware-run-preflight-btn"
          disabled={isOtaLocked || !otaStore.fotValidated || otaStore.isRunningPreflight}
          onclick={() => void handleRunPreflight()}
          class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-accent-emerald/50 bg-accent-emerald/12 px-3.5 text-xs font-medium text-accent-emerald hover:bg-accent-emerald/20 ${
            isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
          }`}
        >
          <ShieldCheck class="h-3.5 w-3.5" />
          <span>
            {otaStore.isRunningPreflight
              ? m.firmware.preflight.runningButton
              : m.firmware.preflight.runButton}
          </span>
        </button>
      {/snippet}

      {#if profileMismatch && detectedPatchProfile}
        <StatusBanner variant="warning" compact title={m.firmware.flow.profileMismatchTitle}>
          {#snippet icon()}
            <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-amber" />
          {/snippet}
          <p>{m.firmware.flow.profileMismatchBody(otaStore.selectedTarget, detectedPatchProfile)}</p>
          {#snippet action()}
            <button
              type="button"
              disabled={isOtaLocked}
              onclick={alignTargetToDetectedProfile}
              class="studio-btn-primary studio-focus-ring shrink-0 rounded-full bg-accent-amber px-3 py-1 text-[11px] font-semibold text-studio-on-accent"
            >
              {m.firmware.flow.alignTargetButton(detectedPatchProfile)}
            </button>
          {/snippet}
        </StatusBanner>
      {/if}

      {#if otaStore.preflight}
        <div class="space-y-2.5 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3.5 text-xs">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="break-all font-mono text-[11px] text-studio-muted">
              {otaStore.preflight.fotPath}
            </span>
            <span
              class={`shrink-0 rounded-full border px-2 py-0.5 font-mono text-[10px] font-semibold ${
                otaStore.preflight.ready
                  ? 'border-accent-emerald/45 bg-accent-emerald/15 text-accent-emerald'
                  : 'border-accent-rose/45 bg-accent-rose/15 text-accent-rose'
              }`}
            >
              {otaStore.preflight.ready
                ? m.firmware.preflight.passedBadge
                : m.firmware.preflight.blockedBadge}
            </span>
          </div>

          <div class="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {#each otaStore.preflight.checks as chk (chk.id)}
              <div class="flex items-center gap-2 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-panel px-2.5 py-1.5">
                {#if chk.passed}
                  <CheckCircle2 class="h-3.5 w-3.5 shrink-0 text-accent-emerald" />
                {:else}
                  <XCircle class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
                {/if}
                <span class="truncate text-[11px] text-studio-ink">
                  {formatOtaPreflightCheckDetail(chk, m)}
                </span>
              </div>
            {/each}
          </div>
        </div>
      {:else}
        <p class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface px-3.5 py-3 text-xs text-studio-muted">
          {step1Ready ? m.firmware.flow.summaryPreflightPending : m.firmware.flow.summaryNotReady}
        </p>
      {/if}

      <div class="flex justify-end border-t border-studio-border-soft pt-3">
        <button
          type="button"
          data-testid="firmware-next-step3-btn"
          onclick={() => selectStep(3)}
          class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
        >
          <span>{m.firmware.flow.nextToConfirm}</span>
          <ArrowRight class="h-3.5 w-3.5" />
        </button>
      </div>
    </SectionCard>
  {/if}

  <!-- Step 3: 5 项安全确认清单（默认全未勾选）+ 进度与 >= 5s 强保连守卫 -->
  {#if showStep3}
    <SectionCard headingLevel="h2" title={m.firmware.step2.title} testId="firmware-step-3">
      {#snippet icon()}
        <ShieldCheck class="mt-0.5 h-4 w-4 text-accent-emerald" />
      {/snippet}

      {#snippet headerRight()}
        {#if isMobileFormFactor}
          <button
            type="button"
            disabled={isOtaLocked || !otaStore.fotValidated || otaStore.isRunningPreflight}
            onclick={() => void handleRunPreflight()}
            class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex min-h-[36px] items-center gap-1.5 rounded-full border border-accent-emerald/50 bg-accent-emerald/12 px-3 py-1 text-xs font-medium text-accent-emerald"
          >
            <ShieldCheck class="h-3.5 w-3.5" />
            <span>
              {otaStore.isRunningPreflight
                ? m.firmware.preflight.runningButton
                : m.firmware.preflight.runButton}
            </span>
          </button>
        {/if}
        <span class="font-mono text-xs text-studio-muted tabular-nums">
          {m.firmware.step2.checkedProgress(otaStore.checkedCount, m.firmware.step2.safetySteps.length)}
        </span>
      {/snippet}

      <div class="space-y-2">
        {#each m.firmware.step2.safetySteps as step, idx (idx)}
          <label
            data-testid={`firmware-safety-step-${idx}`}
            class={`flex items-start gap-3 rounded-[var(--studio-radius-inner)] border border-transparent px-3.5 transition-colors ${
              isMobileFormFactor ? 'min-h-[48px] items-center py-3' : 'py-2.5'
            } ${
              isOtaLocked
                ? 'cursor-not-allowed bg-studio-surface/65 text-studio-disabled'
                : 'cursor-pointer bg-studio-surface text-studio-ink hover:border-[var(--studio-card-border)]'
            }`}
          >
            <input
              type="checkbox"
              disabled={isOtaLocked}
              checked={otaStore.checklist[idx]}
              onchange={() => otaStore.toggleStep(idx)}
              class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
            />
            <span class="text-xs leading-relaxed">
              <strong class="mr-1.5 font-mono text-accent-amber">0{idx + 1}.</strong>
              {step}
            </span>
          </label>
        {/each}
      </div>

      {#if showProgressCard}
        <div class="mt-4 space-y-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface p-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2 text-xs">
            <span class="font-semibold text-studio-ink">{m.firmware.progress.title}</span>
            <span class="font-mono text-accent-cyan tabular-nums">
              {m.firmware.progress.blocksLabel(
                otaStore.otaProgress.blocksSent,
                otaStore.otaProgress.totalBlocks,
                otaStore.progressPercent,
              )}
            </span>
          </div>

          <div class="h-2.5 w-full overflow-hidden rounded-full bg-studio-elevated">
            <div
              class={`h-full rounded-full transition-[width,background-color] duration-200 ${
                otaStore.otaProgress.phase === 'failed'
                  ? 'bg-accent-rose'
                  : otaStore.otaProgress.phase === 'completed'
                    ? 'bg-accent-emerald'
                    : 'bg-accent-amber'
              }`}
              style={`width: ${otaStore.progressPercent}%;`}
            ></div>
          </div>

          {#if otaStore.otaProgress.phase === 'handshaking'}
            <StatusBanner variant="info" compact>
              {#snippet icon()}
                <Loader2 class="mt-0.5 h-4 w-4 animate-spin text-accent-cyan" />
              {/snippet}
              <span class="text-accent-cyan">{m.firmware.progress.handshakingBanner}</span>
            </StatusBanner>
          {:else if otaStore.otaProgress.phase === 'streaming'}
            <StatusBanner variant="warning" compact>
              {#snippet icon()}
                <Loader2 class="mt-0.5 h-4 w-4 animate-spin text-accent-amber" />
              {/snippet}
              <span class="text-accent-amber tabular-nums">
                {m.firmware.progress.streamingBanner(
                  otaStore.otaProgress.blocksSent,
                  otaStore.otaProgress.totalBlocks,
                  otaStore.progressPercent,
                )}
              </span>
            </StatusBanner>
          {:else if otaStore.isPostCommitHolding}
            <StatusBanner
              variant="danger"
              compact
              title={m.firmware.progress.holdTitle(otaStore.holdRemainingSec)}
            >
              {#snippet icon()}
                <Clock class="mt-0.5 h-4 w-4 animate-pulse text-accent-rose" />
              {/snippet}
              <p class="text-studio-ink">{m.firmware.progress.holdWarning}</p>
            </StatusBanner>
          {:else if otaStore.otaProgress.phase === 'completed'}
            <div
              data-testid="firmware-ota-completed-banner"
              class="rounded-[var(--studio-radius-inner)] border border-accent-emerald/45 bg-accent-emerald/12 px-3 py-2 text-xs leading-relaxed text-accent-emerald"
            >
              {completedBannerMessage}
            </div>
          {:else if otaStore.otaProgress.phase === 'preview_simulated'}
            <StatusBanner variant="info" compact>
              <span class="text-accent-cyan">{m.firmware.progress.previewSimulatedBanner}</span>
            </StatusBanner>
          {:else if otaStore.otaProgress.phase === 'failed'}
            <StatusBanner variant="danger" compact>
              {#snippet icon()}
                <XCircle class="mt-0.5 h-4 w-4 text-accent-rose" />
              {/snippet}
              <span class="break-words text-accent-rose">
                {m.firmware.progress.failedBanner(
                  otaStore.otaProgress.lastError ?? m.errors.byCode.TRANSPORT_IO,
                )}
              </span>
            </StatusBanner>
          {/if}
        </div>
      {/if}

      {#if statusMessage}
        <div class="mt-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface px-3 py-2 text-xs text-studio-ink tabular-nums">
          {statusMessage}
        </div>
      {/if}

      <div class="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-studio-border-soft pt-3.5">
        <div class="flex items-center gap-2 text-xs text-studio-muted">
          <AlertTriangle class="h-4 w-4 shrink-0 text-accent-amber" />
          <span>{m.firmware.step2.singleBankNotice}</span>
        </div>

        <div class="flex flex-wrap items-center gap-2.5">
          {#if remainingSafetyChecks > 0 && !isOtaLocked}
            <span class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2.5 py-1 text-[11px] font-medium text-accent-amber tabular-nums">
              {m.firmware.step2.remainingStepsHint(remainingSafetyChecks)}
            </span>
          {/if}

          <button
            type="button"
            disabled={!otaStore.canStartFlash}
            onclick={() => void handleStartOta()}
            class={`studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex min-h-[44px] items-center justify-center gap-2 rounded-full border border-transparent bg-accent-amber px-5 text-xs font-semibold text-studio-on-accent ${
              isMobileFormFactor ? 'w-full py-2.5' : 'py-2'
            }`}
          >
            <UploadCloud class="h-4 w-4" />
            <span>{m.firmware.step2.startFlashButton(otaStore.selectedTarget)}</span>
          </button>
        </div>
      </div>
    </SectionCard>
  {/if}
</PageContainer>
