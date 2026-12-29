<script lang="ts">
import {
  AlertTriangle,
  Bluetooth,
  CheckCircle2,
  Clock,
  Cpu,
  FileCheck2,
  Hammer,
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
import type { PatchProfileId } from '../lib/types';

let fotFileInput: HTMLInputElement | null = null;
let selectedBuildProfile = $state<PatchProfileId>('v2-full');
let m = $derived(i18nStore.m);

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
      return m.firmware.statusNotices.preflightBlocked(notice.reason);
    case 'post_commit_hold_active':
      return m.firmware.statusNotices.postCommitHoldActive(notice.remainingSec);
    case 'ota_completed':
      return m.firmware.statusNotices.otaCompleted(notice.target);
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

function openFotPicker(): void {
  fotFileInput?.click();
}

async function handleFotFileChange(event: Event): Promise<void> {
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
  const transport = deviceStore.getTransport();
  if (!transport || !otaStore.baselineFotPath.trim()) return;
  await otaStore.inspectFotPath(transport, otaStore.baselineFotPath);
}

async function handleRunPreflight(): Promise<void> {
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

<div class="space-y-4">
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-3">
        <div class="flex h-11 w-11 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
          <Cpu class="h-5 w-5" />
        </div>
        <div>
          <p class="text-xs text-studio-muted">{m.firmware.currentVersionLabel}</p>
          <h2 class="text-base font-bold text-studio-ink">{trackCopy.label}</h2>
          <p class="font-mono text-[11px] text-studio-subtle">
            {m.firmware.versionLine(
              displayedFirmwareVersion,
              deviceStore.snapshot.diagnostics.btChip,
              deviceStore.snapshot.diagnostics.ampRightMasterAddr,
              deviceStore.snapshot.diagnostics.ampLeftSlaveAddr,
            )}
          </p>
        </div>
      </div>

      <div class="inline-flex items-center gap-2 rounded-xl border border-accent-rose/45 bg-accent-rose/10 px-3 py-2 text-xs text-accent-rose">
        <ShieldAlert class="h-4 w-4 shrink-0" />
        <span>{m.firmware.bleOnlyWarningBanner}</span>
      </div>
    </div>
  </section>

  <!-- 目标固件轨道选择卡片 -->
  <section class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
    {#each targetProfiles as profile (profile.id)}
      <button
        type="button"
        onclick={() => {
          otaStore.selectTarget(profile.id);
          if (profile.id !== 'stock-1.2.5') {
            selectedBuildProfile = profile.id;
          }
        }}
        class={`flex flex-col items-start rounded-2xl border p-4 text-left transition-all ${
          otaStore.selectedTarget === profile.id
            ? 'border-accent-amber/75 bg-accent-amber/10'
            : 'border-studio-border bg-studio-panel hover:bg-studio-elevated/50'
        }`}
      >
        <div class="mb-2 flex w-full items-center justify-between gap-2">
          <span class="rounded-md border border-studio-border bg-studio-bg px-2 py-0.5 text-[10px] font-medium text-accent-cyan">
            {profile.badge}
          </span>
          {#if otaStore.selectedTarget === profile.id}
            <CheckCircle2 class="h-4 w-4 text-accent-amber" />
          {/if}
        </div>
        <h3 class="text-sm font-semibold text-studio-ink">{profile.title}</h3>
        <p class="mt-1.5 text-xs leading-relaxed text-studio-muted">{profile.summary}</p>
      </button>
    {/each}
  </section>

  <!-- 离线 .fot 补丁构建与官方 1.2.5 回滚工作台 -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <div class="flex items-center gap-2">
          <Hammer class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">{m.firmware.builder.title}</h3>
        </div>
        <p class="mt-0.5 text-xs text-studio-muted">{m.firmware.builder.subtitle}</p>
      </div>

      <button
        type="button"
        onclick={() => otaStore.selectRollbackStock125()}
        class="inline-flex items-center gap-1.5 rounded-xl border border-accent-cyan/45 bg-accent-cyan/10 px-3 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
      >
        <RotateCcw class="h-3.5 w-3.5" />
        <span>{m.firmware.builder.rollbackStockButton}</span>
      </button>
    </div>

    <div class="grid grid-cols-1 gap-3 lg:grid-cols-12">
      <div class="space-y-2.5 lg:col-span-7">
        <div>
          <label for="baseline-fot-path" class="mb-1 block text-xs text-studio-muted">
            {m.firmware.builder.baselinePathLabel}
          </label>
          <input
            id="baseline-fot-path"
            type="text"
            bind:value={otaStore.baselineFotPath}
            placeholder={m.firmware.builder.baselinePathPlaceholder}
            class="w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-2 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
          />
        </div>

        <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3">
          <input
            type="checkbox"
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
        <div class="flex flex-wrap gap-1.5">
          {#each PATCH_PROFILE_IDS as pid (pid)}
            <button
              type="button"
              onclick={() => {
                selectedBuildProfile = pid;
                otaStore.selectTarget(pid);
              }}
              class={`rounded-lg border px-2.5 py-1 font-mono text-xs font-medium ${
                selectedBuildProfile === pid
                  ? 'border-accent-amber/70 bg-accent-amber/15 text-accent-amber'
                  : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
              }`}
            >
              {pid}
            </button>
          {/each}
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={otaStore.isBuildingPatch || !otaStore.baselineFotPath.trim()}
            onclick={() => void handleBuildOfflinePatch()}
            class="inline-flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-accent-amber px-3 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45"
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
            disabled={!otaStore.baselineFotPath.trim()}
            onclick={() => void handleInspectPath()}
            class="inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated disabled:cursor-not-allowed disabled:opacity-45"
          >
            <FileCheck2 class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{m.firmware.builder.inspectPathButton}</span>
          </button>
        </div>
      </div>
    </div>
  </section>

  <!-- 第一步：镜像校验与刷前预检 -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <FileCheck2 class="h-4 w-4 text-accent-cyan" />
        <h3 class="text-sm font-semibold text-studio-ink">{m.firmware.step1.title}</h3>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onclick={openFotPicker}
          class="inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          <Bluetooth class="h-3.5 w-3.5 text-accent-cyan" />
          <span>{m.firmware.step1.chooseFileButton}</span>
        </button>

        <button
          type="button"
          disabled={!otaStore.fotValidated || otaStore.isRunningPreflight}
          onclick={() => void handleRunPreflight()}
          class="inline-flex items-center gap-1.5 rounded-xl border border-accent-emerald/50 bg-accent-emerald/12 px-3 py-1.5 text-xs font-medium text-accent-emerald hover:bg-accent-emerald/20 disabled:cursor-not-allowed disabled:opacity-45"
        >
          <ShieldCheck class="h-3.5 w-3.5" />
          <span>
            {otaStore.isRunningPreflight
              ? m.firmware.preflight.runningButton
              : m.firmware.preflight.runButton}
          </span>
        </button>
      </div>
    </div>

    <input
      bind:this={fotFileInput}
      type="file"
      accept=".fot,.bin"
      onchange={handleFotFileChange}
      class="hidden"
    />

    <div class="rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3 text-xs space-y-2">
      {#if otaStore.fotCheck}
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="font-mono text-studio-ink">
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
          <p class="font-mono text-[11px] text-accent-cyan">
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
            i18nStore.formatNumber(FOT_CONSTANTS.QUALCOMM_122_SIZE),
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
      <div class="rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3 space-y-2 text-xs">
        <div class="flex items-center justify-between">
          <span class="font-mono text-[11px] text-studio-muted">{otaStore.preflight.fotPath}</span>
          <span
            class={`rounded-md border px-2 py-0.5 font-mono text-[10px] font-semibold ${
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
              <span class="truncate text-[11px] text-studio-ink">{chk.detail}</span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </section>

  <!-- 第二步：5 项安全确认清单（默认全未勾选）+ 1,674 块进度与 >= 5s 强保连守卫 -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <ShieldCheck class="h-4 w-4 text-accent-emerald" />
        <h3 class="text-sm font-semibold text-studio-ink">{m.firmware.step2.title}</h3>
      </div>
      <span class="font-mono text-xs text-studio-muted tabular-nums">
        {m.firmware.step2.checkedProgress(otaStore.checkedCount, m.firmware.step2.safetySteps.length)}
      </span>
    </div>

    <div class="space-y-2">
      {#each m.firmware.step2.safetySteps as step, idx (idx)}
        <label class="flex cursor-pointer items-start gap-3 rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5 hover:border-studio-border">
          <input
            type="checkbox"
            checked={otaStore.checklist[idx]}
            onchange={() => otaStore.toggleStep(idx)}
            class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
          />
          <span class="text-xs leading-relaxed text-studio-ink">
            <strong class="mr-1.5 font-mono text-accent-amber">0{idx + 1}.</strong>
            {step}
          </span>
        </label>
      {/each}
    </div>

    {#if otaStore.otaProgress.blocksSent > 0 || otaStore.isPostCommitHolding || otaStore.otaProgress.phase === 'completed'}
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
            class="h-full rounded-full bg-accent-amber transition-all duration-200"
            style={`width: ${otaStore.progressPercent}%;`}
          ></div>
        </div>

        {#if otaStore.isPostCommitHolding}
          <div
            role="alert"
            class="flex items-start gap-2.5 rounded-xl border border-accent-rose/60 bg-accent-rose/12 p-3 text-xs"
          >
            <Clock class="mt-0.5 h-4 w-4 shrink-0 animate-pulse text-accent-rose" />
            <div class="space-y-1">
              <p class="font-semibold text-accent-rose">
                {m.firmware.progress.holdTitle(otaStore.holdRemainingSec)}
              </p>
              <p class="leading-relaxed text-studio-ink">{m.firmware.progress.holdWarning}</p>
            </div>
          </div>
        {:else if otaStore.otaProgress.phase === 'completed'}
          <div class="rounded-xl border border-accent-emerald/45 bg-accent-emerald/12 px-3 py-2 text-xs text-accent-emerald">
            {m.firmware.progress.completedBanner}
          </div>
        {/if}
      </div>
    {/if}

    {#if statusMessage}
      <div class="mt-3 rounded-xl border border-studio-border bg-studio-bg px-3 py-2 text-xs text-studio-ink">
        {statusMessage}
      </div>
    {/if}

    <div class="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-studio-border-soft pt-3.5">
      <div class="flex items-center gap-2 text-xs text-studio-muted">
        <AlertTriangle class="h-4 w-4 text-accent-amber" />
        <span>{m.firmware.step2.singleBankNotice}</span>
      </div>

      <button
        type="button"
        disabled={!otaStore.canStartFlash}
        onclick={() => void handleStartOta()}
        class="inline-flex items-center gap-2 rounded-xl bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
      >
        <UploadCloud class="h-4 w-4" />
        <span>{m.firmware.step2.startFlashButton(otaStore.selectedTarget)}</span>
      </button>
    </div>
  </section>
</div>
