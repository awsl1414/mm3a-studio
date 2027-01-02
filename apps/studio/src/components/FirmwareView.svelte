<script lang="ts">
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  Clock,
  Loader2,
  Power,
  RotateCcw,
  ShieldCheck,
  UploadCloud,
  XCircle,
} from '@lucide/svelte';
import { untrack } from 'svelte';
import { formatCommandError } from '../lib/i18n';
import {
  formatOtaDetectedProfileLabel,
  formatOtaPreflightBlockingReason,
  formatOtaPreflightCheckDetail,
  formatOtaPreparedSourceLabel,
  formatOtaSafetySteps,
  formatOtaStatusNotice,
  formatOtaTargetDisplayLabel,
} from '../lib/i18n/ota-formatter';
import { buildOtaLinkKey, deviceStore, otaStore } from '../lib/stores';
import {
  createInitialOtaWizardState,
  deriveOtaWizard,
  type OtaWizardInputs,
  type OtaWizardStep,
  transitionOtaWizard,
} from '../lib/stores/ota-wizard-machine';
import type { CommandError } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import FirmwareCurrentStatusHeader from './firmware/FirmwareCurrentStatusHeader.svelte';
import FirmwareOtaProgressCard from './firmware/FirmwareOtaProgressCard.svelte';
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
  xresSilentPack: otaStore.xresSilentPack,
  activeFotPath: otaStore.activeFotPath,
  preflight: otaStore.preflight,
  isRunningPreflight: otaStore.isRunningPreflight,
  lastPreflightError,
  checklist: otaStore.checklist,
  otaProgress: otaStore.otaProgress,
  isFlashing: otaStore.isFlashing,
  otaLinkKey,
  pendingPostOtaLinkReset: otaStore.pendingPostOtaLinkReset,
});
let wizard = $derived(deriveOtaWizard(wizardInputs, wizardState.activeStep));
let activeStep = $derived(wizardState.activeStep);
let isOtaLocked = $derived(wizard.isOtaLocked);
let isOtaCompleted = $derived(otaStore.otaProgress.phase === 'completed');
let isOtaFailed = $derived(otaStore.otaProgress.phase === 'failed');
let isChecklistReadOnly = $derived(isOtaLocked || isOtaCompleted);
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
let showStep2BlueLedTip = $derived(!step2Ready && !(otaStore.preflight?.bleConnected ?? false));
let preflightBlockingHint = $derived(
  otaStore.preflight && !otaStore.preflight.ready && otaStore.preflight.blockingReason
    ? formatOtaPreflightBlockingReason(otaStore.preflight.blockingReason, m)
    : null,
);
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
let silentPackOutOfSync = $derived(wizard.silentPackOutOfSync);
let canEnterStep3 = $derived(wizard.canEnterStep3);
let isPreflightActionPrimary = $derived(
  !profileMismatch &&
    !silentPackOutOfSync &&
    (Boolean(otaStore.preflight && !otaStore.preflight.ready) || Boolean(lastPreflightError)),
);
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

let statusMessage = $derived(
  otaStore.statusNotice
    ? formatOtaStatusNotice(otaStore.statusNotice, m, (n) => viewI18n.formatNumber(n))
    : null,
);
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
  if (isOtaLocked) return;
  if (step < 3 && (isOtaCompleted || isOtaFailed)) {
    otaStore.resetTerminalProgressIfIdle();
    lastPreflightError = null;
    const resetState = { activeStep: step, lastAutoPreflightKey: '' };
    const result = transitionOtaWizard(resetState, { type: 'select_step', step }, wizardInputs);
    wizardState = result.state;
    return;
  }
  const result = transitionOtaWizard(wizardState, { type: 'select_step', step }, wizardInputs);
  wizardState = result.state;
}

function handleRetryPreflightAfterFailure(): void {
  if (isOtaLocked) return;
  otaStore.resetTerminalProgressIfIdle();
  lastPreflightError = null;
  if (isMobileFormFactor) {
    wizardState = { activeStep: 2, lastAutoPreflightKey: '' };
    void handleRunPreflight();
    return;
  }
  const resetState = { activeStep: 2 as OtaWizardStep, lastAutoPreflightKey: '' };
  const result = transitionOtaWizard(resetState, { type: 'select_step', step: 2 }, wizardInputs);
  wizardState = result.state;
}

function handlePostOtaGoConsole(): void {
  if (isOtaLocked) return;
  otaStore.resetTerminalProgressIfIdle();
  wizardState = { activeStep: 1, lastAutoPreflightKey: '' };
  lastPreflightError = null;
  deviceStore.navigateSection('console');
}

function handlePostOtaRestart(): void {
  if (isOtaLocked) return;
  otaStore.resetTerminalProgressIfIdle();
  wizardState = { activeStep: 1, lastAutoPreflightKey: '' };
  lastPreflightError = null;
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
  <!-- 顶部当前固件状态 + 内置版本摘要 + 精简无线升级提醒 + 3 步水平向导进度条 -->
  <SectionCard class="space-y-3.5">
    <FirmwareCurrentStatusHeader />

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
      data-testid="firmware-collapsed-step-1"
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
      data-testid="firmware-collapsed-step-2"
      data-ready={step2Ready ? '1' : '0'}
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
      {silentPackOutOfSync}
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
          class={`studio-focus-ring inline-flex items-center gap-1.5 rounded-full border px-3.5 text-xs ${
            isPreflightActionPrimary
              ? 'studio-btn-primary studio-disabled-accent border-transparent bg-accent-amber font-semibold text-studio-on-accent'
              : 'studio-btn-glass studio-disabled-surface border-accent-emerald/50 bg-accent-emerald/12 font-medium text-accent-emerald hover:bg-accent-emerald/20'
          } ${isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'}`}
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
              class="studio-btn-secondary studio-focus-ring studio-disabled-surface shrink-0 rounded-full border border-accent-amber/50 bg-studio-panel px-3 py-1 text-[11px] font-medium text-accent-amber hover:bg-accent-amber/12"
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
              <div class="flex items-start gap-2 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-panel px-2.5 py-1.5">
                {#if chk.passed}
                  <CheckCircle2 class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-emerald" />
                {:else}
                  <XCircle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-rose" />
                {/if}
                <span class="min-w-0 text-[11px] leading-snug text-studio-ink break-words">
                  {formatOtaPreflightCheckDetail(chk, m, otaStore.preflight.blockingReason)}
                </span>
              </div>
            {/each}
          </div>

          {#if preflightBlockingHint}
            <p
              data-testid="firmware-preflight-blocking-hint"
              class="flex items-center gap-1.5 pt-0.5 text-[11px] font-medium text-accent-amber"
            >
              <AlertTriangle class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span>{m.firmware.preflight.blockingHintLabel(preflightBlockingHint)}</span>
            </p>
          {/if}
        </div>
      {:else}
        <p class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface px-3.5 py-3 text-xs text-studio-muted">
          {step1Ready ? m.firmware.flow.summaryPreflightPending : m.firmware.flow.summaryNotReady}
        </p>
      {/if}

      {#if showStep2BlueLedTip}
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
            class={`studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border px-4 py-1.5 text-xs ${
              canEnterStep3 && !otaStore.isRunningPreflight
                ? 'studio-btn-primary border-transparent bg-accent-amber font-semibold text-studio-on-accent'
                : 'studio-btn-secondary border-[var(--studio-card-border)] bg-studio-panel font-medium text-studio-muted'
            }`}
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
              isChecklistReadOnly
                ? 'cursor-not-allowed bg-studio-surface/65 text-studio-disabled'
                : 'cursor-pointer bg-studio-surface text-studio-ink hover:border-[var(--studio-card-border)]'
            }`}
          >
            <input
              type="checkbox"
              disabled={isChecklistReadOnly}
              checked={otaStore.checklist[idx]}
              onchange={() => otaStore.toggleStep(idx)}
              class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--color-accent-amber)]"
            />
            <span class="text-xs leading-relaxed">
              <strong
                class={`mr-1.5 font-mono ${isChecklistReadOnly ? 'text-studio-disabled' : 'text-accent-amber'}`}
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
        class="mt-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/75 px-3.5 py-3 text-xs leading-relaxed"
      >
        <p class="font-semibold text-studio-ink">{m.firmware.step2.postFlashRecoveryTitle}</p>
        <p class="mt-1 text-[11.5px] text-studio-muted">{m.firmware.step2.postFlashRecoveryBody}</p>
        {#if showRollbackPeqCleanNote}
          <p
            data-testid="firmware-rollback-peq-note"
            class="mt-2 border-t border-studio-border-soft pt-2 text-[11.5px] text-studio-ink"
          >
            {m.firmware.step2.rollbackPeqCleanNote}
          </p>
        {/if}
      </div>

      {#if showProgressCard}
        <FirmwareOtaProgressCard />
      {/if}

      {#if statusMessage && !showProgressCard}
        <div
          data-testid="firmware-ota-status-notice"
          class="mt-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface px-3 py-2 text-xs text-studio-ink tabular-nums"
        >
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
        {#if isOtaCompleted}
          <div class="flex items-center gap-2 text-xs text-studio-muted">
            {#if otaStore.postOtaReconnectState === 'reconnected'}
              <CheckCircle2 class="h-4 w-4 shrink-0 text-accent-emerald" />
              <span>{m.firmware.progress.footerReconnectedHint}</span>
            {:else}
              <Clock class="h-4 w-4 shrink-0 text-accent-cyan" />
              <span>{m.firmware.progress.footerWaitingHint}</span>
            {/if}
          </div>

          <div
            data-testid="firmware-ota-completed-actions"
            class={`flex flex-wrap items-center gap-2.5 ${
              isMobileFormFactor ? 'w-full flex-col items-stretch' : ''
            }`}
          >
            <button
              type="button"
              data-testid="firmware-ota-restart-btn"
              onclick={handlePostOtaRestart}
              class={`studio-btn-glass studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
                isMobileFormFactor ? 'w-full py-2.5' : 'py-2'
              }`}
            >
              <RotateCcw class="h-3.5 w-3.5" />
              <span>{m.firmware.progress.restartWizardButton}</span>
            </button>

            <button
              type="button"
              data-testid="firmware-ota-done-console-btn"
              onclick={handlePostOtaGoConsole}
              class={`studio-btn-primary studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-2 rounded-full border border-transparent bg-accent-emerald px-5 text-xs font-semibold text-studio-on-accent ${
                isMobileFormFactor ? 'w-full py-2.5' : 'py-2'
              }`}
            >
              <ArrowLeft class="h-4 w-4" />
              <span>{m.firmware.progress.returnToConsoleButton}</span>
            </button>
          </div>
        {:else if isOtaFailed && !wizard.canStartFlash}
          <div class="flex items-center gap-2 text-xs text-studio-muted">
            <AlertTriangle class="h-4 w-4 shrink-0 text-accent-rose" />
            <span>{m.firmware.progress.footerFailedHint}</span>
          </div>

          <div
            data-testid="firmware-ota-failed-actions"
            class={`flex flex-wrap items-center gap-2.5 ${
              isMobileFormFactor ? 'w-full flex-col items-stretch' : ''
            }`}
          >
            <button
              type="button"
              data-testid="firmware-ota-restart-btn"
              onclick={handlePostOtaRestart}
              class={`studio-btn-glass studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
                isMobileFormFactor ? 'w-full py-2.5' : 'py-2'
              }`}
            >
              <RotateCcw class="h-3.5 w-3.5" />
              <span>{m.firmware.progress.restartWizardButton}</span>
            </button>

            <button
              type="button"
              data-testid="firmware-ota-retry-preflight-btn"
              onclick={handleRetryPreflightAfterFailure}
              class={`studio-btn-primary studio-focus-ring inline-flex min-h-[44px] items-center justify-center gap-2 rounded-full border border-transparent bg-accent-amber px-5 text-xs font-semibold text-studio-on-accent ${
                isMobileFormFactor ? 'w-full py-2.5' : 'py-2'
              }`}
            >
              <ShieldCheck class="h-4 w-4" />
              <span>{m.firmware.progress.retryPreflightButton}</span>
            </button>
          </div>
        {:else}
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
        {/if}
      </div>
    </SectionCard>
  {/if}
</PageContainer>
