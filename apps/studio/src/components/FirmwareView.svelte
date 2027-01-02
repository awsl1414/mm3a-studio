<script lang="ts">
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  Clock,
  Cpu,
  Loader2,
  Power,
  ShieldAlert,
  ShieldCheck,
  UploadCloud,
  XCircle,
} from '@lucide/svelte';
import { untrack } from 'svelte';
import { formatCommandError } from '../lib/i18n';
import {
  formatOtaCompletedBanner,
  formatOtaDetectedProfileLabel,
  formatOtaPreflightCheckDetail,
  formatOtaPreparedSourceLabel,
  formatOtaSafetySteps,
  formatOtaStatusNotice,
  formatOtaTargetDisplayLabel,
} from '../lib/i18n/ota-formatter';
import { buildOtaLinkKey, deviceStore, otaStore } from '../lib/stores';
import { isLegacyV2VolumeDevice } from '../lib/stores/ota.svelte';
import {
  createInitialOtaWizardState,
  deriveOtaWizard,
  type OtaWizardInputs,
  type OtaWizardStep,
  transitionOtaWizard,
} from '../lib/stores/ota-wizard-machine';
import type { CommandError } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import FirmwarePrepareStep from './firmware/FirmwarePrepareStep.svelte';
import { PageContainer, SectionCard, StatusBanner } from './ui';

let wizardState = $state(createInitialOtaWizardState());
let lastPreflightError = $state<CommandError | null>(null);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let resolvedPlatform = $derived(deviceStore.extendedPlatform);
let isMobileFormFactor = $derived(resolvedPlatform.formFactor === 'mobile');
let otaLinkKey = $derived(buildOtaLinkKey(deviceStore.snapshot, deviceStore.isPreviewMode));
let wizardInputs = $derived<OtaWizardInputs>({
  isMobileFormFactor,
  selectedTarget: otaStore.selectedTarget,
  fotCheck: otaStore.fotCheck,
  inspectedPatch: otaStore.inspectedPatch,
  preparedSource: otaStore.preparedSource,
  activeFotPath: otaStore.activeFotPath,
  preflight: otaStore.preflight,
  isRunningPreflight: otaStore.isRunningPreflight,
  lastPreflightError,
  checklist: otaStore.checklist,
  otaProgress: otaStore.otaProgress,
  isFlashing: otaStore.isFlashing,
  otaLinkKey,
});
let wizard = $derived(deriveOtaWizard(wizardInputs, wizardState.activeStep));
let activeStep = $derived(wizardState.activeStep);
let isOtaLocked = $derived(wizard.isOtaLocked);
let safetySteps = $derived(
  formatOtaSafetySteps(
    otaStore.preparedSource,
    m,
    otaStore.selectedTarget,
    otaStore.preparedBaselineVersion,
  ),
);
let remainingSafetyChecks = $derived(wizard.remainingSafetyChecks);
let step1Ready = $derived(wizard.step1Ready);
let step2Ready = $derived(wizard.step2Ready);
let wizardSteps = $derived(
  wizard.steps.map((desc) => ({
    ...desc,
    label: [m.firmware.flow.step1Short, m.firmware.flow.step2Short, m.firmware.flow.step3Short][
      desc.stepNum - 1
    ],
  })),
);
let detectedPatchProfile = $derived(wizard.detectedPatchProfile);
let profileMismatch = $derived(wizard.profileMismatch);
let canEnterStep3 = $derived(wizard.canEnterStep3);
let preflightButtonLabel = $derived(
  otaStore.isRunningPreflight
    ? m.firmware.preflight.runningButton
    : otaStore.preflight
      ? m.firmware.preflight.rerunButton
      : m.firmware.preflight.runButton,
);

function isStepDisabled(step: OtaWizardStep): boolean {
  return wizard.steps[step - 1].disabled;
}

function alignTargetToDetectedProfile(): void {
  if (!detectedPatchProfile) return;
  if (detectedPatchProfile === 'stock-1.2.5') {
    otaStore.selectRollbackStock125();
  } else {
    otaStore.selectTarget(detectedPatchProfile);
  }
}

// 监听实时设备拓扑指纹变化：非 OTA 锁定期间立即失效陈旧预检并重置强相关确认项。
$effect(() => {
  const linkKey = otaLinkKey;
  untrack(() => {
    if (otaStore.syncDeviceLinkState(linkKey)) lastPreflightError = null;
  });
});

// 单一状态机协调步骤锁定/回退与自动预检去重，消除多段松散 $effect 级联震荡。
$effect(() => {
  const inputs = wizardInputs;
  void wizardState.activeStep;
  untrack(() => {
    const result = transitionOtaWizard(wizardState, { type: 'reconcile_inputs' }, inputs);
    if (
      result.state.activeStep !== wizardState.activeStep ||
      result.state.lastAutoPreflightKey !== wizardState.lastAutoPreflightKey
    ) {
      wizardState = result.state;
    }
    if (result.shouldClearPreflightError && lastPreflightError) lastPreflightError = null;
    if (result.shouldRunAutoPreflight && result.derived.preflightAutoKey) {
      wizardState = transitionOtaWizard(
        wizardState,
        { type: 'mark_auto_preflight_attempted', key: result.derived.preflightAutoKey },
        inputs,
      ).state;
      void handleRunPreflight();
    }
  });
});

let trackCopy = $derived(m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack]);
let isLegacyV2Device = $derived(isLegacyV2VolumeDevice(deviceStore.snapshot));
let displayedFirmwareVersion = $derived(
  deviceStore.snapshot.connected && deviceStore.snapshot.firmwareVersion
    ? deviceStore.snapshot.firmwareVersion
    : m.common.connection.disconnected,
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
    ['completed', 'failed', 'preview_simulated'].includes(otaStore.otaProgress.phase),
);
let showRollbackPeqCleanNote = $derived(
  otaStore.selectedTarget === 'stock-1.2.5' || otaStore.selectedTarget === 'v2-lite',
);

let step1SummaryText = $derived.by(() => {
  const sourceLabel = formatOtaPreparedSourceLabel(otaStore.preparedSource, m);
  if (otaStore.inspectedPatch) {
    const meta = m.firmware.builder.verifiedMeta(
      formatOtaDetectedProfileLabel(
        otaStore.inspectedPatch.detectedProfile,
        otaStore.selectedTarget,
        otaStore.preparedBaselineVersion,
        m,
      ),
      viewI18n.formatNumber(otaStore.inspectedPatch.sizeBytes),
      otaStore.inspectedPatch.romProductId,
      otaStore.inspectedPatch.bootTag,
    );
    return sourceLabel ? `${meta} · ${sourceLabel}` : meta;
  }
  if (otaStore.fotCheck?.valid) {
    const meta = `${otaStore.fotCheck.fileName} · ${viewI18n.formatNumber(otaStore.fotCheck.sizeBytes)} B`;
    return sourceLabel ? `${meta} · ${sourceLabel}` : meta;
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

let showStep1 = $derived(wizard.showStep1);
let showStep2 = $derived(wizard.showStep2);
let showStep3 = $derived(wizard.showStep3);

function selectStep(step: OtaWizardStep): void {
  const result = transitionOtaWizard(wizardState, { type: 'select_step', step }, wizardInputs);
  wizardState = result.state;
}

async function handleRunPreflight(): Promise<void> {
  if (isOtaLocked || !step1Ready || otaStore.isRunningPreflight) return;
  const report = await otaStore.runPreflight();
  lastPreflightError = report ? null : (otaStore.lastError ?? lastPreflightError);
}

async function handleStartOta(): Promise<void> {
  if (!wizard.canStartFlash || !otaStore.canStartFlash) return;
  const sourceTrack = deviceStore.snapshot.connected ? deviceStore.snapshot.firmwareTrack : null;
  await otaStore.startBleFf15Ota(undefined, sourceTrack);
}
</script>

<PageContainer>
  <!-- 顶部当前固件状态 + 精简无线升级提醒 + 3 步水平向导进度条 -->
  <SectionCard class="space-y-3.5">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-3">
        <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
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
          <div class="flex flex-wrap items-center gap-2">
            <h2 class="text-sm font-bold text-studio-ink">
              {deviceStore.isOnline ? trackCopy.label : m.common.firmwareBadge.offlineLabel}
            </h2>
            {#if isLegacyV2Device}
              <span
                data-testid="firmware-current-update-badge"
                class="rounded-full border border-accent-amber/45 bg-accent-amber/15 px-2 py-0.5 text-[10px] font-semibold text-accent-amber whitespace-nowrap"
              >
                {m.firmware.upgradeHint.updateAvailableBadge}
              </span>
            {/if}
          </div>
        </div>
      </div>

      <StatusBanner variant="danger" compact class="w-full sm:w-auto">
        {#snippet icon()}
          <ShieldAlert class="h-3.5 w-3.5 text-accent-rose" />
        {/snippet}
        <span class="text-accent-rose">{m.firmware.bleOnlyWarningBanner}</span>
      </StatusBanner>
    </div>

    <div
      data-testid="firmware-wizard-stepper"
      class="grid grid-cols-3 gap-1.5 border-t border-studio-border-soft pt-3 sm:gap-2"
    >
      {#each wizardSteps as item (item.stepNum)}
        <button
          type="button"
          data-wizard-step={item.stepNum}
          data-active={activeStep === item.stepNum ? '1' : '0'}
          disabled={item.disabled}
          onclick={() => selectStep(item.stepNum)}
          class={`studio-focus-ring flex min-h-[44px] flex-col items-center justify-center gap-1 rounded-[var(--studio-radius-inner)] border px-1.5 py-2 text-center text-[11px] font-medium transition-colors sm:min-h-0 sm:flex-row sm:justify-start sm:gap-2 sm:px-3 sm:text-left sm:text-xs ${
            activeStep === item.stepNum
              ? 'border-accent-amber/55 bg-accent-amber/12 text-studio-ink disabled:cursor-not-allowed'
              : item.disabled
                ? 'studio-disabled-surface cursor-not-allowed border-studio-border-soft bg-studio-surface/65 text-studio-disabled'
                : item.done
                  ? 'cursor-pointer border-accent-emerald/40 bg-accent-emerald/10 text-accent-emerald hover:bg-accent-emerald/15'
                  : 'cursor-pointer border-transparent bg-studio-surface text-studio-muted hover:text-studio-ink'
          }`}
        >
          <span
            class={`inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-full font-mono text-[10px] font-bold ${
              activeStep === item.stepNum
                ? 'bg-accent-amber/20 text-accent-amber'
                : item.disabled
                  ? 'bg-studio-bg/70 text-studio-disabled'
                  : item.done
                    ? 'bg-accent-emerald/20 text-accent-emerald'
                    : 'bg-studio-bg text-studio-subtle'
            }`}
          >
            {#if item.done && (isOtaLocked || !item.disabled)}
              <CheckCircle2 class="h-3.5 w-3.5" />
            {:else}
              {item.stepNum}
            {/if}
          </span>
          <span class="w-full min-w-0 truncate sm:w-auto sm:flex-1">
            {item.label}
          </span>
        </button>
      {/each}
    </div>
  </SectionCard>

  <!-- 已完成/折叠步骤的一行摘要条（桌面聚焦模式下可随时点击回改） -->
  {#if !isMobileFormFactor && activeStep > 1}
    <button
      type="button"
      disabled={isStepDisabled(1)}
      onclick={() => selectStep(1)}
      class={`studio-focus-ring flex w-full items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border px-4 py-2.5 text-left text-xs transition-colors ${
        isStepDisabled(1)
          ? 'cursor-not-allowed border-studio-border-soft bg-studio-surface/65 text-studio-disabled'
          : 'cursor-pointer border-[var(--studio-card-border-soft)] bg-studio-panel hover:bg-studio-surface'
      }`}
    >
      <span class="flex min-w-0 items-center gap-2">
        {#if step1Ready}
          <CheckCircle2
            class={`h-3.5 w-3.5 shrink-0 ${isStepDisabled(1) ? 'text-studio-disabled' : 'text-accent-emerald'}`}
          />
        {:else}
          <AlertTriangle
            class={`h-3.5 w-3.5 shrink-0 ${isStepDisabled(1) ? 'text-studio-disabled' : 'text-accent-amber'}`}
          />
        {/if}
        <span class={`font-semibold ${isStepDisabled(1) ? 'text-studio-disabled' : 'text-studio-ink'}`}>
          1. {m.firmware.flow.step1Short}
        </span>
        <span
          class={`truncate font-mono text-[11px] ${isStepDisabled(1) ? 'text-studio-disabled' : 'text-studio-muted'}`}
        >
          {step1SummaryText}
        </span>
      </span>
      <span
        class={`shrink-0 text-[11px] font-medium ${isStepDisabled(1) ? 'text-studio-disabled' : 'text-accent-cyan'}`}
      >
        {m.firmware.flow.editStep}
      </span>
    </button>
  {/if}

  {#if !isMobileFormFactor && activeStep === 3}
    <button
      type="button"
      disabled={isStepDisabled(2)}
      onclick={() => selectStep(2)}
      class={`studio-focus-ring flex w-full items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border px-4 py-2.5 text-left text-xs transition-colors ${
        isStepDisabled(2)
          ? 'cursor-not-allowed border-studio-border-soft bg-studio-surface/65 text-studio-disabled'
          : 'cursor-pointer border-[var(--studio-card-border-soft)] bg-studio-panel hover:bg-studio-surface'
      }`}
    >
      <span class="flex min-w-0 items-center gap-2">
        {#if step2Ready}
          <CheckCircle2
            class={`h-3.5 w-3.5 shrink-0 ${isStepDisabled(2) ? 'text-studio-disabled' : 'text-accent-emerald'}`}
          />
        {:else}
          <AlertTriangle
            class={`h-3.5 w-3.5 shrink-0 ${isStepDisabled(2) ? 'text-studio-disabled' : 'text-accent-amber'}`}
          />
        {/if}
        <span class={`font-semibold ${isStepDisabled(2) ? 'text-studio-disabled' : 'text-studio-ink'}`}>
          2. {m.firmware.flow.step2Short}
        </span>
        <span
          class={`truncate text-[11px] ${isStepDisabled(2) ? 'text-studio-disabled' : 'text-studio-muted'}`}
        >
          {step2SummaryText}
        </span>
      </span>
      <span
        class={`shrink-0 text-[11px] font-medium ${isStepDisabled(2) ? 'text-studio-disabled' : 'text-accent-cyan'}`}
      >
        {m.firmware.flow.editStep}
      </span>
    </button>
  {/if}

  <!-- Step 1: 准备固件（独立子组件：自动获取 / 导入本地 .fot / 本地基线离线构建） -->
  {#if showStep1}
    <FirmwarePrepareStep
      {isOtaLocked}
      {isMobileFormFactor}
      {profileMismatch}
      {detectedPatchProfile}
      onAlignTarget={alignTargetToDetectedProfile}
      onNextStep={() => selectStep(2)}
    />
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
          <span>{preflightButtonLabel}</span>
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

      {#if lastPreflightError}
        <StatusBanner variant="danger" compact testId="firmware-preflight-error-banner">
          {#snippet icon()}
            <XCircle class="mt-0.5 h-4 w-4 text-accent-rose" />
          {/snippet}
          <span class="break-words text-accent-rose">
            {formatCommandError(lastPreflightError, m, viewI18n.locale)}
          </span>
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

          <div class="grid grid-cols-1 gap-1.5 sm:grid-cols-2 sm:[&>:last-child:nth-child(odd)]:col-span-2">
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

      {#if !step2Ready}
        <StatusBanner
          variant="info"
          compact
          testId="firmware-step2-blue-led-tip"
          title={m.firmware.preflight.blueLedTipTitle}
        >
          {#snippet icon()}
            <Power class="mt-0.5 h-4 w-4 text-accent-cyan" />
          {/snippet}
          <p class="text-studio-ink">{m.firmware.preflight.blueLedTipBody}</p>
        </StatusBanner>
      {/if}

      {#if !isMobileFormFactor}
        <div class="flex flex-wrap items-center justify-between gap-2 border-t border-studio-border-soft pt-3">
          <div class="text-[11px] text-studio-muted">
            {#if !step2Ready && !otaStore.isRunningPreflight && !profileMismatch}
              <span>{m.firmware.flow.preflightRequiredHint}</span>
            {/if}
          </div>
          <button
            type="button"
            data-testid="firmware-next-step3-btn"
            disabled={!canEnterStep3 || otaStore.isRunningPreflight}
            onclick={() => selectStep(3)}
            class="studio-btn-primary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
          >
            <span>{m.firmware.flow.nextToConfirm}</span>
            <ArrowRight class="h-3.5 w-3.5" />
          </button>
        </div>
      {/if}
    </SectionCard>
  {/if}

  <!-- Step 3: 5 项安全确认清单（默认全未勾选）+ 进度与 >= 5s 强保连守卫 -->
  {#if showStep3}
    <SectionCard headingLevel="h2" title={m.firmware.step2.title} testId="firmware-step-3">
      {#snippet icon()}
        <ShieldCheck class="mt-0.5 h-4 w-4 text-accent-emerald" />
      {/snippet}

      {#snippet headerRight()}
        <span class="font-mono text-xs text-studio-muted tabular-nums">
          {m.firmware.step2.checkedProgress(otaStore.checkedCount, safetySteps.length)}
        </span>
      {/snippet}

      <div class="space-y-2">
        {#each safetySteps as step, idx (idx)}
          <label
            data-testid={`firmware-safety-step-${idx}`}
            class={`flex items-start gap-3 rounded-[var(--studio-radius-inner)] border border-transparent px-3.5 transition-colors ${
              isMobileFormFactor ? 'min-h-[48px] py-3' : 'py-2.5'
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
              class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--color-accent-amber)]"
            />
            <span class="text-xs leading-relaxed">
              <strong
                class={`mr-1.5 font-mono ${isOtaLocked ? 'text-studio-disabled' : 'text-accent-amber'}`}
              >
                0{idx + 1}.
              </strong>
              {step}
            </span>
          </label>
        {/each}
      </div>

      <div
        data-testid="firmware-post-flash-recovery-card"
        class="mt-3 rounded-[var(--studio-radius-inner)] border border-accent-cyan/35 bg-accent-cyan/8 px-3.5 py-3 text-xs leading-relaxed"
      >
        <p class="font-semibold text-studio-ink">{m.firmware.step2.postFlashRecoveryTitle}</p>
        <p class="mt-1 text-studio-muted">{m.firmware.step2.postFlashRecoveryBody}</p>
        {#if showRollbackPeqCleanNote}
          <p
            data-testid="firmware-rollback-peq-note"
            class="mt-2 border-t border-accent-cyan/25 pt-2 text-studio-ink"
          >
            {m.firmware.step2.rollbackPeqCleanNote}
          </p>
        {/if}
      </div>

      {#if showProgressCard}
        <div
          data-testid="firmware-ota-progress-card"
          class="mt-4 space-y-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface p-3.5"
        >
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
                <Loader2 class="h-4 w-4 animate-spin text-accent-cyan" />
              {/snippet}
              <span class="text-accent-cyan">{m.firmware.progress.handshakingBanner}</span>
            </StatusBanner>
          {:else if otaStore.otaProgress.phase === 'streaming'}
            <StatusBanner variant="warning" compact>
              {#snippet icon()}
                <Loader2 class="h-4 w-4 animate-spin text-accent-amber" />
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
              <p class="mt-1 text-[11px] text-studio-muted">{m.firmware.step2.postFlashRecoveryBody}</p>
            </StatusBanner>
          {:else if otaStore.otaProgress.phase === 'completed'}
            <div
              data-testid="firmware-ota-completed-banner"
              role="status"
              class={`rounded-[var(--studio-radius-control)] border px-4 py-3.5 text-xs leading-relaxed ${
                otaStore.sourceTrack === 'Stock125'
                  ? 'border-accent-amber/60 bg-accent-amber/12 text-studio-ink ring-1 ring-accent-amber/25'
                  : 'border-accent-emerald/50 bg-accent-emerald/12 text-studio-ink'
              }`}
            >
              <div class="flex items-start gap-3">
                <span
                  class={`mt-0.5 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full border ${
                    otaStore.sourceTrack === 'Stock125'
                      ? 'border-accent-amber/45 bg-accent-amber/20 text-accent-amber'
                      : 'border-accent-emerald/40 bg-accent-emerald/20 text-accent-emerald'
                  }`}
                >
                  {#if otaStore.sourceTrack === 'Stock125'}
                    <Power class="h-4 w-4" />
                  {:else}
                    <CheckCircle2 class="h-4 w-4" />
                  {/if}
                </span>
                <div class="min-w-0 space-y-1">
                  <p
                    class={`text-sm font-bold leading-snug ${
                      otaStore.sourceTrack === 'Stock125'
                        ? 'text-accent-amber'
                        : 'text-accent-emerald'
                    }`}
                  >
                    {otaStore.sourceTrack === 'Stock125'
                      ? m.firmware.progress.completedFromStock125Title
                      : otaStore.sourceTrack === 'V2Lite' ||
                          otaStore.sourceTrack === 'V2Full' ||
                          otaStore.sourceTrack === 'V2Debug'
                        ? m.firmware.progress.completedFromV2Title
                        : m.firmware.progress.completedTitle}
                  </p>
                  <p class="text-xs leading-relaxed text-studio-ink">{completedBannerMessage}</p>
                  {#if otaStore.sourceTrack === 'V2Lite' || otaStore.sourceTrack === 'V2Full' || otaStore.sourceTrack === 'V2Debug'}
                    <p class="pt-0.5 text-[11px] text-studio-muted">
                      {m.firmware.progress.completedFromV2Fallback}
                    </p>
                  {/if}
                </div>
              </div>
            </div>
          {:else if otaStore.otaProgress.phase === 'preview_simulated'}
            <StatusBanner variant="info" compact>
              <span class="text-accent-cyan">{m.firmware.progress.previewSimulatedBanner}</span>
            </StatusBanner>
          {:else if otaStore.otaProgress.phase === 'failed'}
            <StatusBanner variant="danger" compact>
              {#snippet icon()}
                <XCircle class="h-4 w-4 text-accent-rose" />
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

      <StatusBanner
        variant="warning"
        compact
        role="note"
        title={m.firmware.riskNotice.title}
        testId="firmware-risk-disclaimer-card"
        class="mt-4"
      >
        {#snippet icon()}
          <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-amber" />
        {/snippet}
        <p class="text-studio-ink">
          {otaStore.selectedTarget === 'stock-1.2.5'
            ? m.firmware.riskNotice.bodyStock
            : m.firmware.riskNotice.bodyCustom}
        </p>
        <p class="mt-1.5 text-studio-muted">{m.firmware.riskNotice.precautions}</p>
      </StatusBanner>

      <div class="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-studio-border-soft pt-3.5">
        <div class="flex items-center gap-2 text-xs text-studio-muted">
          <AlertTriangle class="h-4 w-4 shrink-0 text-accent-amber" />
          <span>{m.firmware.step2.singleBankNotice}</span>
        </div>

        <div
          class={`flex flex-wrap items-center gap-2.5 ${
            isMobileFormFactor ? 'w-full flex-col items-stretch' : ''
          }`}
        >
          {#if remainingSafetyChecks > 0 && !isOtaLocked}
            <span
              class={`rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2.5 py-1 text-center text-[11px] font-medium text-accent-amber tabular-nums ${
                isMobileFormFactor ? 'self-start' : ''
              }`}
            >
              {m.firmware.step2.remainingStepsHint(remainingSafetyChecks)}
            </span>
          {/if}

          <button
            type="button"
            disabled={!wizard.canStartFlash}
            onclick={() => void handleStartOta()}
            class={`studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex min-h-[44px] items-center justify-center gap-2 rounded-full border border-transparent bg-accent-amber px-5 text-xs font-semibold text-studio-on-accent ${
              isMobileFormFactor ? 'w-full py-2.5' : 'py-2'
            }`}
          >
            {#if isOtaLocked}
              <Loader2 class="h-4 w-4 animate-spin" />
            {:else}
              <UploadCloud class="h-4 w-4" />
            {/if}
            <span>
              {m.firmware.step2.startFlashButton(
                formatOtaTargetDisplayLabel(
                  otaStore.selectedTarget,
                  otaStore.preparedBaselineVersion,
                  m,
                ),
              )}
            </span>
          </button>
        </div>
      </div>
    </SectionCard>
  {/if}
</PageContainer>
