<script lang="ts">
import {
  AlertTriangle,
  Bluetooth,
  CheckCircle2,
  Clock,
  Cpu,
  FileCheck2,
  FolderOpen,
  Hammer,
  Loader2,
  RotateCcw,
  ShieldAlert,
  ShieldCheck,
  UploadCloud,
  VolumeX,
  XCircle,
} from '@lucide/svelte';
import { FOT_CONSTANTS, PATCH_PROFILE_IDS } from '../lib/constants';
import { formatCommandError } from '../lib/i18n';
import { deviceStore, i18nStore, otaStore } from '../lib/stores';
import {
  type FotPrecheckErrorCode,
  OTA_TARGET_PROFILE_IDS,
  type OtaStatusNotice,
} from '../lib/stores/ota.svelte';
import { normalizeCommandError } from '../lib/transport';
import type { PatchProfileId } from '../lib/types';
import {
  LiquidCardSelector,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  StatusBanner,
} from './ui';

const buildProfileItems = PATCH_PROFILE_IDS.map((pid) => ({ id: pid }));

let fotFileInput: HTMLInputElement | null = null;
let selectedBuildProfile = $state<PatchProfileId>('v2-full');
let m = $derived(i18nStore.m);
let resolvedPlatform = $derived(deviceStore.extendedPlatform);
let isMobileFormFactor = $derived(resolvedPlatform.formFactor === 'mobile');

let isOtaLocked = $derived(otaStore.isOtaActive || otaStore.isFlashing);
let remainingSafetyChecks = $derived(
  Math.max(0, m.firmware.step2.safetySteps.length - otaStore.checkedCount),
);
let step1Ready = $derived(otaStore.fotValidated);
let step2Ready = $derived(Boolean(otaStore.preflight?.ready));
let step3Ready = $derived(remainingSafetyChecks === 0);

let targetProfiles = $derived(
  OTA_TARGET_PROFILE_IDS.map((profileId) => ({
    id: profileId,
    ...m.firmware.profiles[profileId],
  })),
);

function formatPrecheckError(
  errorCode: FotPrecheckErrorCode,
  sizeBytes: number,
  actualProductId?: string,
): string {
  switch (errorCode) {
    case 'mislabeled_qualcomm_e10':
      return m.firmware.precheckErrors.mislabeled_qualcomm_e10(i18nStore.formatNumber(sizeBytes));
    case 'invalid_size':
      return m.firmware.precheckErrors.invalid_size(
        i18nStore.formatNumber(FOT_CONSTANTS.EXPECTED_SIZE),
        i18nStore.formatNumber(sizeBytes),
      );
    case 'invalid_magic':
      return m.firmware.precheckErrors.invalid_magic;
    case 'invalid_product_id':
      return m.firmware.precheckErrors.invalid_product_id(actualProductId ?? '0x00000000');
  }
}

function formatPreflightBlockingReason(reason: string): string {
  const dict = m.firmware.preflight.blockingReasons as Record<string, string>;
  return dict[reason] ?? dict.unknown;
}

function formatPreflightCheckDetail(check: {
  id: string;
  passed: boolean;
  detail: string;
}): string {
  const dict = m.firmware.preflight.checks as Record<string, { passed: string; failed: string }>;
  const localized = dict[check.id];
  if (localized) {
    return check.passed ? localized.passed : localized.failed;
  }
  return check.detail;
}

function formatStatusNotice(notice: OtaStatusNotice): string {
  switch (notice.kind) {
    case 'fot_valid':
      return m.firmware.statusNotices.fotValid(
        notice.fileName,
        i18nStore.formatNumber(notice.sizeBytes),
      );
    case 'fot_error':
      return formatPrecheckError(notice.errorCode, notice.sizeBytes, notice.actualProductId);
    case 'file_read_failed':
      return m.firmware.statusNotices.fileReadFailed;
    case 'patch_built':
      return m.firmware.statusNotices.patchBuilt(
        notice.fileName,
        notice.profile,
        notice.xresSilentPack ? m.firmware.statusNotices.silentPackSuffix : '',
      );
    case 'rollback_selected':
      return m.firmware.statusNotices.rollbackSelected;
    case 'preflight_ready':
      return m.firmware.statusNotices.preflightReady;
    case 'preflight_blocked':
      return m.firmware.statusNotices.preflightBlocked(
        formatPreflightBlockingReason(notice.reason),
      );
    case 'ota_in_progress':
      return notice.phase === 'handshaking'
        ? m.firmware.statusNotices.otaHandshaking(notice.target)
        : m.firmware.statusNotices.otaStreaming(notice.target);
    case 'post_commit_hold_active':
      return m.firmware.statusNotices.postCommitHoldActive(notice.remainingSec);
    case 'ota_completed':
      return m.firmware.statusNotices.otaCompleted(notice.target);
    case 'ota_failed':
      return m.firmware.statusNotices.otaFailed(notice.message);
    case 'preview_simulated':
      return m.firmware.statusNotices.previewSimulated(notice.target);
    case 'preview_switched':
      return m.firmware.statusNotices.previewSwitched(notice.target);
    case 'ready_for_ble_flash':
      return m.firmware.statusNotices.readyForBleFlash;
  }
}

let trackCopy = $derived(m.common.firmwareTracks[deviceStore.snapshot.firmwareTrack]);
let displayedFirmwareVersion = $derived(
  deviceStore.snapshot.connected && deviceStore.snapshot.firmwareVersion
    ? deviceStore.snapshot.firmwareVersion
    : m.common.connection.disconnected,
);
let fotErrorMessage = $derived(
  otaStore.fotCheck?.errorCode
    ? formatPrecheckError(
        otaStore.fotCheck.errorCode,
        otaStore.fotCheck.sizeBytes,
        otaStore.fotCheck.actualProductId,
      )
    : null,
);
let otaCommandErrorMessage = $derived(
  otaStore.lastError ? formatCommandError(otaStore.lastError, m, i18nStore.locale) : null,
);
let statusMessage = $derived(
  otaStore.statusNotice ? formatStatusNotice(otaStore.statusNotice) : null,
);
let showProgressCard = $derived(
  otaStore.otaProgress.blocksSent > 0 ||
    otaStore.isOtaActive ||
    otaStore.isPostCommitHolding ||
    otaStore.otaProgress.phase === 'completed' ||
    otaStore.otaProgress.phase === 'failed' ||
    otaStore.otaProgress.phase === 'preview_simulated',
);

async function handleBrowseBaselineFot(): Promise<void> {
  if (isOtaLocked) return;
  const transport = deviceStore.getTransport();
  if (!transport) return;
  try {
    const picked = await transport.pickFotFile(m.firmware.builder.pickBaselineTitle);
    if (picked) {
      otaStore.baselineFotPath = picked;
    }
  } catch (err) {
    otaStore.lastError = normalizeCommandError(err);
  }
}

async function openFotPicker(): Promise<void> {
  if (isOtaLocked) return;
  const transport = deviceStore.getTransport();
  if (transport && !deviceStore.isPreviewMode) {
    try {
      const picked = await transport.pickFotFile(m.firmware.builder.pickImageTitle);
      if (picked) {
        await otaStore.inspectFotPath(transport, picked);
      }
      return;
    } catch (err) {
      otaStore.lastError = normalizeCommandError(err);
      return;
    }
  }
  fotFileInput?.click();
}

async function handleFotFileChange(event: Event): Promise<void> {
  if (isOtaLocked) return;
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  try {
    const buffer = await file.arrayBuffer();
    otaStore.inspectFotBytes(file.name, buffer);
  } catch {
    otaStore.clearFot();
    otaStore.setStatusNotice({ kind: 'file_read_failed' });
  }
  input.value = '';
}

async function handleBuildOfflinePatch(): Promise<void> {
  if (isOtaLocked) return;
  const transport = deviceStore.getTransport();
  if (!transport) return;
  await otaStore.buildOfflinePatch(
    transport,
    selectedBuildProfile,
    otaStore.baselineFotPath,
    otaStore.xresSilentPack,
  );
}

async function handleInspectPath(): Promise<void> {
  if (isOtaLocked) return;
  const transport = deviceStore.getTransport();
  if (!transport || !otaStore.baselineFotPath.trim()) return;
  await otaStore.inspectFotPath(transport, otaStore.baselineFotPath);
}

async function handleRunPreflight(): Promise<void> {
  if (isOtaLocked) return;
  const transport = deviceStore.getTransport();
  if (!transport) return;
  await otaStore.runPreflight(transport);
}

async function handleStartOta(): Promise<void> {
  if (!otaStore.canStartFlash) return;
  const transport = deviceStore.getTransport();
  if (!transport) return;
  await otaStore.startBleFf15Ota(transport);
}
</script>

<PageContainer>
  <SectionCard>
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-3">
        <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
          <Cpu class="h-5 w-5" />
        </div>
        <div>
          <p class="text-xs text-studio-muted">{m.firmware.currentVersionLabel}</p>
          <h2 class="text-base font-bold text-studio-ink">
            {deviceStore.isOnline ? trackCopy.label : m.common.firmwareBadge.offlineLabel}
          </h2>
          <p class="font-mono text-[11px] text-studio-subtle">
            {m.firmware.versionLine(displayedFirmwareVersion)}
          </p>
        </div>
      </div>

      <StatusBanner variant="danger" compact>
        {#snippet icon()}
          <ShieldAlert class="mt-0.5 h-4 w-4 text-accent-rose" />
        {/snippet}
        <span class="text-accent-rose">{m.firmware.bleOnlyWarningBanner}</span>
      </StatusBanner>
    </div>

    <!-- 清晰三步升级路线概览 -->
    <div class="grid grid-cols-1 gap-2 border-t border-studio-border-soft pt-3 sm:grid-cols-3">
      <div
        class={`flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium ${
          step1Ready
            ? 'border-accent-emerald/45 bg-accent-emerald/10 text-accent-emerald'
            : 'border-studio-border-soft bg-studio-bg/75 text-studio-ink'
        }`}
      >
        <CheckCircle2 class={`h-3.5 w-3.5 shrink-0 ${step1Ready ? 'text-accent-emerald' : 'text-accent-amber'}`} />
        <span class="truncate">{m.firmware.flow.step1Short}</span>
      </div>
      <div
        class={`flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium ${
          step2Ready
            ? 'border-accent-emerald/45 bg-accent-emerald/10 text-accent-emerald'
            : 'border-studio-border-soft bg-studio-bg/75 text-studio-muted'
        }`}
      >
        <CheckCircle2 class={`h-3.5 w-3.5 shrink-0 ${step2Ready ? 'text-accent-emerald' : 'text-studio-subtle'}`} />
        <span class="truncate">{m.firmware.flow.step2Short}</span>
      </div>
      <div
        class={`flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium ${
          step3Ready
            ? 'border-accent-emerald/45 bg-accent-emerald/10 text-accent-emerald'
            : 'border-studio-border-soft bg-studio-bg/75 text-studio-muted'
        }`}
      >
        <CheckCircle2 class={`h-3.5 w-3.5 shrink-0 ${step3Ready ? 'text-accent-emerald' : 'text-studio-subtle'}`} />
        <span class="truncate">{m.firmware.flow.step3Short}</span>
      </div>
    </div>
  </SectionCard>

  <!-- 目标固件轨道选择卡片 -->
  <LiquidCardSelector
    items={targetProfiles}
    value={otaStore.selectedTarget}
    disabled={isOtaLocked}
    accent="amber"
    columnsClass="grid-cols-1 sm:grid-cols-2 lg:grid-cols-4"
    cardClass="items-start rounded-2xl p-4 text-left"
    ariaLabel={m.firmware.currentVersionLabel}
    slotName="firmware-target-tracks"
    onSelect={(_, profile) => {
      otaStore.selectTarget(profile.id);
      if (profile.id !== 'stock-1.2.5') {
        selectedBuildProfile = profile.id;
      }
    }}
  >
    {#snippet renderItem(profile, selected, itemDisabled)}
      <div class="mb-2 flex w-full items-center justify-between gap-2">
        <span
          class={`rounded-md border px-2 py-0.5 text-[10px] font-medium ${
            itemDisabled
              ? 'border-studio-border-soft bg-studio-bg/60 text-studio-disabled'
              : 'border-studio-border bg-studio-bg text-accent-cyan'
          }`}
        >
          {profile.badge}
        </span>
        {#if selected}
          <CheckCircle2 class="studio-check-pop h-4 w-4 text-accent-amber" />
        {/if}
      </div>
      <h3 class={`text-sm font-semibold ${itemDisabled ? 'text-studio-disabled' : 'text-studio-ink'}`}>
        {profile.title}
      </h3>
      <p
        class={`mt-1.5 text-xs leading-relaxed ${
          itemDisabled ? 'text-studio-disabled' : 'text-studio-muted'
        }`}
      >
        {profile.summary}
      </p>
    {/snippet}
  </LiquidCardSelector>

  <!-- 离线 .fot 补丁构建与官方 1.2.5 回滚工作台（仅支持离线构建的桌面端呈现） -->
  {#if resolvedPlatform.supportsOfflineFirmwareBuild}
  <div data-testid="firmware-offline-builder">
  <SectionCard title={m.firmware.builder.title} subtitle={m.firmware.builder.subtitle}>
    {#snippet icon()}
      <Hammer class="mt-0.5 h-4 w-4 text-accent-amber" />
    {/snippet}

    {#snippet headerRight()}
      <button
        type="button"
        disabled={isOtaLocked}
        onclick={() => otaStore.selectRollbackStock125()}
        class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-accent-cyan/45 bg-accent-cyan/10 px-3 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
      >
        <RotateCcw class="h-3.5 w-3.5" />
        <span>{m.firmware.builder.rollbackStockButton}</span>
      </button>
    {/snippet}

    <div class="grid grid-cols-1 gap-3 lg:grid-cols-12">
      <div class="space-y-2.5 lg:col-span-7">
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
              class="studio-focus-ring studio-disabled-input min-w-0 flex-1 rounded-xl border border-studio-border bg-studio-bg px-3 py-2 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
            />
            <button
              type="button"
              disabled={isOtaLocked}
              onclick={() => void handleBrowseBaselineFot()}
              class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
            >
              <FolderOpen class="h-3.5 w-3.5 text-accent-cyan" />
              <span>{m.firmware.builder.browseButton}</span>
            </button>
          </div>
        </div>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3">
          <input
            type="checkbox"
            disabled={isOtaLocked}
            bind:checked={otaStore.xresSilentPack}
            class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
          />
          <div>
            <div class="flex items-center gap-1.5 text-xs font-medium text-studio-ink">
              <VolumeX class="h-3.5 w-3.5 text-accent-amber" />
              <span>{m.firmware.builder.silentPackTitle}</span>
            </div>
            <p class="mt-0.5 text-[11px] text-studio-muted">{m.firmware.builder.silentPackDesc}</p>
          </div>
        </label>
      </div>

      <div class="flex flex-col justify-between gap-2.5 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3 lg:col-span-5">
        <LiquidGlassSegment
          items={buildProfileItems}
          value={selectedBuildProfile}
          role="radiogroup"
          ariaLabel={m.firmware.builder.title}
          slotName="firmware-build-profiles"
          accent="amber"
          disabled={isOtaLocked}
          trackClass="gap-1 p-1"
          itemClass="flex items-center justify-center rounded-lg px-2 py-1 font-mono text-xs font-medium"
          onChange={(pid) => {
            selectedBuildProfile = pid;
            otaStore.selectTarget(pid);
          }}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={isOtaLocked
                ? 'text-studio-disabled'
                : active
                  ? 'text-accent-amber'
                  : 'text-studio-muted'}
            >
              {entry.id}
            </span>
          {/snippet}
        </LiquidGlassSegment>

        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={isOtaLocked || otaStore.isBuildingPatch || !otaStore.baselineFotPath.trim()}
            onclick={() => void handleBuildOfflinePatch()}
            class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex flex-1 items-center justify-center gap-1.5 rounded-xl border border-transparent bg-accent-amber px-3 py-2 text-xs font-semibold text-studio-on-accent"
          >
            <Hammer class="h-3.5 w-3.5" />
            <span>
              {otaStore.isBuildingPatch
                ? m.firmware.builder.buildingButton
                : m.firmware.builder.buildButton(selectedBuildProfile)}
            </span>
          </button>

          <button
            type="button"
            disabled={isOtaLocked || !otaStore.baselineFotPath.trim()}
            onclick={() => void handleInspectPath()}
            class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
          >
            <FileCheck2 class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{m.firmware.builder.inspectPathButton}</span>
          </button>
        </div>
      </div>
    </div>
  </SectionCard>
  </div>
  {/if}

  <!-- 第一步：镜像校验与刷前预检 -->
  <SectionCard title={m.firmware.step1.title}>
    {#snippet icon()}
      <FileCheck2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
    {/snippet}

    {#snippet headerRight()}
      <button
        type="button"
        disabled={isOtaLocked}
        onclick={() => void openFotPicker()}
        class={`studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${
          isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
        }`}
      >
        <Bluetooth class="h-3.5 w-3.5 text-accent-cyan" />
        <span>{m.firmware.step1.chooseFileButton}</span>
      </button>

      <button
        type="button"
        disabled={isOtaLocked || !otaStore.fotValidated || otaStore.isRunningPreflight}
        onclick={() => void handleRunPreflight()}
        class={`studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-accent-emerald/50 bg-accent-emerald/12 px-3 text-xs font-medium text-accent-emerald hover:bg-accent-emerald/20 ${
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

    <input
      bind:this={fotFileInput}
      type="file"
      accept=".fot,.bin"
      onchange={handleFotFileChange}
      class="hidden"
    />

    <div class="space-y-2 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3 text-xs">
      {#if otaStore.fotCheck}
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="font-mono text-studio-ink tabular-nums">
            {otaStore.fotCheck.fileName} ({i18nStore.formatNumber(otaStore.fotCheck.sizeBytes)} B)
          </span>
          <span
            class={`rounded-md border px-2 py-0.5 font-mono text-[10px] font-semibold ${
              otaStore.fotCheck.valid
                ? 'border-accent-emerald/45 bg-accent-emerald/15 text-accent-emerald'
                : 'border-accent-rose/45 bg-accent-rose/15 text-accent-rose'
            }`}
          >
            {otaStore.fotCheck.valid ? m.firmware.step1.passedBadge : m.firmware.step1.rejectedBadge}
          </span>
        </div>

        {#if otaStore.inspectedPatch}
          <p class="font-mono text-[11px] text-accent-cyan tabular-nums">
            {m.firmware.builder.verifiedMeta(
              otaStore.inspectedPatch.detectedProfile,
              i18nStore.formatNumber(otaStore.inspectedPatch.sizeBytes),
              otaStore.inspectedPatch.romProductId,
              otaStore.inspectedPatch.bootTag,
            )}
          </p>
        {/if}

        {#if fotErrorMessage}
          <p class="text-accent-rose">{fotErrorMessage}</p>
        {/if}
      {:else}
        <p class="text-studio-muted">
          {m.firmware.step1.emptyPrompt(
            i18nStore.formatNumber(FOT_CONSTANTS.EXPECTED_SIZE),
            i18nStore.formatNumber(FOT_CONSTANTS.BLOCKS),
          )}
        </p>
      {/if}

      {#if otaCommandErrorMessage}
        <p class="rounded-lg border border-accent-rose/45 bg-accent-rose/10 px-2.5 py-1.5 text-accent-rose">
          {otaCommandErrorMessage}
        </p>
      {/if}
    </div>

    {#if otaStore.preflight}
      <div class="space-y-2 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3 text-xs">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="break-all font-mono text-[11px] text-studio-muted">
            {otaStore.preflight.fotPath}
          </span>
          <span
            class={`shrink-0 rounded-md border px-2 py-0.5 font-mono text-[10px] font-semibold ${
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
            <div class="flex items-center gap-2 rounded-lg border border-studio-border-soft bg-studio-surface px-2.5 py-1.5">
              {#if chk.passed}
                <CheckCircle2 class="h-3.5 w-3.5 shrink-0 text-accent-emerald" />
              {:else}
                <XCircle class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
              {/if}
              <span class="truncate text-[11px] text-studio-ink">
                {formatPreflightCheckDetail(chk)}
              </span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </SectionCard>

  <!-- 第二步：5 项安全确认清单（默认全未勾选）+ 1,674 块进度与 >= 5s 强保连守卫 -->
  <SectionCard title={m.firmware.step2.title}>
    {#snippet icon()}
      <ShieldCheck class="mt-0.5 h-4 w-4 text-accent-emerald" />
    {/snippet}

    {#snippet headerRight()}
      <span class="font-mono text-xs text-studio-muted tabular-nums">
        {m.firmware.step2.checkedProgress(otaStore.checkedCount, m.firmware.step2.safetySteps.length)}
      </span>
    {/snippet}

    <div class="space-y-2">
      {#each m.firmware.step2.safetySteps as step, idx (idx)}
        <label
          data-testid={`firmware-safety-step-${idx}`}
          class={`flex items-start gap-3 rounded-xl border border-studio-border-soft px-3.5 transition-colors ${
            isMobileFormFactor ? 'min-h-[48px] items-center py-3' : 'py-2.5'
          } ${
            isOtaLocked
              ? 'cursor-not-allowed bg-studio-surface/65 text-studio-disabled'
              : 'cursor-pointer bg-studio-surface text-studio-ink hover:border-studio-border'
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
      <div class="mt-4 space-y-2.5 rounded-xl border border-studio-border bg-studio-bg/85 p-3.5">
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
          <div class="rounded-xl border border-accent-emerald/45 bg-accent-emerald/12 px-3 py-2 text-xs text-accent-emerald">
            {m.firmware.progress.completedBanner}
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
      <div class="mt-3 rounded-xl border border-studio-border bg-studio-bg px-3 py-2 text-xs text-studio-ink tabular-nums">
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
          <span class="rounded-lg border border-accent-amber/35 bg-accent-amber/10 px-2.5 py-1 text-[11px] font-medium text-accent-amber tabular-nums">
            {m.firmware.step2.remainingStepsHint(remainingSafetyChecks)}
          </span>
        {/if}

        <button
          type="button"
          disabled={!otaStore.canStartFlash}
          onclick={() => void handleStartOta()}
          class={`studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center justify-center gap-2 rounded-xl border border-transparent bg-accent-amber px-4 text-xs font-semibold text-studio-on-accent ${
            isMobileFormFactor ? 'min-h-[48px] w-full py-2.5' : 'py-2'
          }`}
        >
          <UploadCloud class="h-4 w-4" />
          <span>{m.firmware.step2.startFlashButton(otaStore.selectedTarget)}</span>
        </button>
      </div>
    </div>
  </SectionCard>
</PageContainer>
