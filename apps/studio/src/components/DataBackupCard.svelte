<script lang="ts">
import {
  AlertCircle,
  Check,
  DatabaseBackup,
  Download,
  FileUp,
  Loader2,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Upload,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { formatCommandError } from '../lib/i18n';
import { storageBackupStore } from '../lib/stores';
import type { CommandError, StorageImportMode, StorageImportReportDto } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import { AppModal, KeyValueRow, LiquidGlassSegment, SectionCard, SettingRow } from './ui';

const IMPORT_MODE_ITEMS: ReadonlyArray<{ id: StorageImportMode }> = [
  { id: 'merge_keep_newer' },
  { id: 'replace_all' },
];

let importMode = $state<StorageImportMode>('merge_keep_newer');
let pasteOpen = $state(false);
let pasteText = $state('');
let fileInput: HTMLInputElement | null = null;
let localFileError = $state<CommandError | null>(null);
let pendingReplaceImport = $state<{ fileName: string; rawJson: string } | null>(null);
let replaceSubmitting = $state(false);
let replaceModalError = $state<string | null>(null);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let copy = $derived(m.settings.backup);
let maintenanceCopy = $derived(copy.maintenance);
let maintenanceReport = $derived(storageBackupStore.maintenanceReport);
let busyExport = $derived(storageBackupStore.busyExport);
let busyImport = $derived(storageBackupStore.busyImport);
let busyMaintenance = $derived(storageBackupStore.busyMaintenance);

let totalStorageBytes = $derived(
  maintenanceReport
    ? maintenanceReport.storageStats.dbBytes +
        maintenanceReport.storageStats.blobsBytes +
        maintenanceReport.storageStats.cacheBytes
    : 0,
);
let totalCurvesCount = $derived(
  maintenanceReport
    ? maintenanceReport.storageStats.customTargetCurves +
        maintenanceReport.storageStats.roomMeasurements
    : 0,
);
let healthStatus = $derived.by(() => {
  if (!maintenanceReport) {
    return {
      label: maintenanceCopy.healthOk,
      badgeClass: 'border-accent-emerald/35 bg-accent-emerald/10 text-accent-emerald',
      dotClass: 'bg-accent-emerald',
    };
  }
  if (maintenanceReport.corruptDbRecovered) {
    return {
      label: maintenanceCopy.healthRecovered,
      badgeClass: 'border-accent-amber/35 bg-accent-amber/10 text-accent-amber',
      dotClass: 'bg-accent-amber',
    };
  }
  if (maintenanceReport.dbIntegrityOk) {
    return {
      label: maintenanceCopy.healthOk,
      badgeClass: 'border-accent-emerald/35 bg-accent-emerald/10 text-accent-emerald',
      dotClass: 'bg-accent-emerald',
    };
  }
  return {
    label: maintenanceCopy.healthWarning,
    badgeClass: 'border-accent-rose/40 bg-accent-rose/10 text-accent-rose',
    dotClass: 'bg-accent-rose',
  };
});

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 KB';
  }
  if (bytes < 1024) {
    return `${Math.round(bytes)} B`;
  }
  const kb = bytes / 1024;
  if (kb < 1024) {
    return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  }
  const mb = kb / 1024;
  return `${mb < 10 ? mb.toFixed(2) : mb.toFixed(1)} MB`;
}

function formatReportSummary(report: StorageImportReportDto): string {
  const parts: string[] = [];
  if (report.peqProfilesApplied > 0) {
    parts.push(copy.summaryParts.peq(report.peqProfilesApplied));
  }
  if (report.customTargetCurvesApplied > 0) {
    parts.push(copy.summaryParts.targets(report.customTargetCurvesApplied));
  }
  if (report.roomMeasurementsApplied > 0) {
    parts.push(copy.summaryParts.measurements(report.roomMeasurementsApplied));
  }
  if (report.communityFavoritesApplied > 0) {
    parts.push(copy.summaryParts.favorites(report.communityFavoritesApplied));
  }
  if (report.kvEntriesApplied > 0) {
    parts.push(copy.summaryParts.settings(report.kvEntriesApplied));
  }
  return parts.length > 0 ? parts.join(' · ') : copy.summaryParts.empty;
}

let feedbackMessage = $derived.by(() => {
  const fb = storageBackupStore.feedback;
  if (!fb) return null;
  switch (fb.kind) {
    case 'export_success':
      return copy.exportSuccess(fb.fileName);
    case 'import_success':
      return copy.importSuccess(formatReportSummary(fb.report));
    case 'maintenance_cleaned':
      return fb.bytesFreed > 0
        ? maintenanceCopy.cleanSuccessFreed(formatBytes(fb.bytesFreed))
        : maintenanceCopy.cleanSuccessCompact;
    case 'empty_input':
      return null;
  }
});

let errorMessage = $derived.by(() => {
  if (localFileError) {
    return formatCommandError(localFileError, m, viewI18n.locale);
  }
  if (storageBackupStore.feedback?.kind === 'empty_input') {
    return copy.emptyInputError;
  }
  return storageBackupStore.lastError
    ? formatCommandError(storageBackupStore.lastError, m, viewI18n.locale)
    : null;
});

onMount(() => storageBackupStore.watchMaintenanceReport());

async function handleExport(): Promise<void> {
  localFileError = null;
  await storageBackupStore.exportBundle();
}

async function runImport(rawJson: string): Promise<boolean> {
  localFileError = null;
  const report = await storageBackupStore.importBundle(rawJson, importMode);
  if (report) {
    pasteText = '';
    pasteOpen = false;
    return true;
  }
  return false;
}

async function handleRunMaintenance(): Promise<void> {
  localFileError = null;
  await storageBackupStore.runMaintenance(true);
}

async function handleBackupFileChange(event: Event): Promise<void> {
  const input = event.currentTarget as HTMLInputElement | null;
  const file = input?.files?.[0];
  localFileError = null;
  try {
    if (!file) return;
    const text = await file.text();
    if (importMode === 'replace_all') {
      replaceModalError = null;
      pendingReplaceImport = { fileName: file.name, rawJson: text };
      return;
    }
    await runImport(text);
  } catch (err) {
    localFileError = {
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : String(err),
      recoverable: true,
    };
  } finally {
    if (input) {
      input.value = '';
    }
  }
}

async function confirmPendingReplaceImport(): Promise<void> {
  const pending = pendingReplaceImport;
  if (!pending || busyImport || replaceSubmitting) return;
  replaceSubmitting = true;
  replaceModalError = null;
  let succeeded = false;
  try {
    succeeded = await runImport(pending.rawJson);
    if (!succeeded) {
      replaceModalError =
        errorMessage ??
        formatCommandError(
          { code: 'INTERNAL_ERROR', message: '', recoverable: true },
          m,
          viewI18n.locale,
        );
    }
  } finally {
    replaceSubmitting = false;
  }
  if (succeeded) {
    replaceModalError = null;
    pendingReplaceImport = null;
  }
}
</script>

<SectionCard
  headingLevel="h2"
  title={copy.title}
  infoTip={copy.privacyNote}
  class="space-y-4"
  testId="data-backup-card"
>
  {#snippet icon()}
    <div
      class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
    >
      <DatabaseBackup class="h-4 w-4" />
    </div>
  {/snippet}

  <!-- 存储健康与缓存整理 -->
  <div
    data-testid="storage-maintenance-panel"
    class="space-y-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface p-3.5"
  >
    <SettingRow
      surface="plain"
      title={maintenanceCopy.sectionTitle}
      description={maintenanceCopy.sectionDesc}
    >
      {#snippet control()}
        <button
          type="button"
          data-testid="storage-maintenance-run-btn"
          disabled={busyMaintenance}
          onclick={() => void handleRunMaintenance()}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          {#if busyMaintenance}
            <RefreshCw class="h-3.5 w-3.5 text-accent-cyan motion-safe:animate-spin" />
          {:else}
            <Sparkles class="h-3.5 w-3.5 text-accent-cyan" />
          {/if}
          <span>
            {busyMaintenance ? maintenanceCopy.cleaningButton : maintenanceCopy.cleanButton}
          </span>
        </button>
      {/snippet}
    </SettingRow>

    {#if maintenanceReport}
      <div class="space-y-2 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-bg/60 px-3 py-2.5">
        <div class="flex items-center justify-between gap-2 text-[11px]">
          <span class="shrink-0 whitespace-nowrap text-studio-subtle">
            {maintenanceCopy.healthLabel}
          </span>
          <span
            data-testid="storage-health-badge"
            class={`inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-medium whitespace-nowrap ${healthStatus.badgeClass}`}
          >
            <span class={`h-1.5 w-1.5 rounded-full ${healthStatus.dotClass}`}></span>
            <span>{healthStatus.label}</span>
          </span>
        </div>

        <KeyValueRow
          label={maintenanceCopy.statsRecordsLabel}
          value={maintenanceCopy.statsSummary(
            maintenanceReport.storageStats.peqProfiles,
            totalCurvesCount,
            maintenanceReport.storageStats.communityFavoritesCache,
          )}
          mono={false}
        />

        <KeyValueRow
          label={maintenanceCopy.statsSpaceLabel}
          value={maintenanceCopy.statsSpaceDetail(
            formatBytes(totalStorageBytes),
            formatBytes(maintenanceReport.storageStats.cacheBytes),
          )}
        />

        <KeyValueRow
          label={maintenanceCopy.lastFreedLabel}
          value={
            maintenanceReport.bytesFreed > 0
              ? formatBytes(maintenanceReport.bytesFreed)
              : maintenanceCopy.lastFreedNone
          }
          tone={maintenanceReport.bytesFreed > 0 ? 'cyan' : 'muted'}
        />
      </div>
    {:else}
      <p class="text-[11px] text-studio-subtle">{maintenanceCopy.loadingHint}</p>
    {/if}
  </div>

  <!-- 导出备份 -->
  <SettingRow title={copy.exportTitle} description={copy.exportDesc}>
    {#snippet control()}
      <button
        type="button"
        data-testid="backup-export-btn"
        disabled={busyExport}
        onclick={() => void handleExport()}
        class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-full bg-accent-cyan px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
      >
        <Download class="h-3.5 w-3.5" />
        <span>{busyExport ? copy.exportingButton : copy.exportButton}</span>
      </button>
    {/snippet}
  </SettingRow>

  <!-- 恢复策略与导入入口 -->
  <div class="space-y-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface p-3.5">
    <div class="flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between">
      <div class="min-w-0">
        <p class="text-xs font-medium text-studio-ink">{copy.importTitle}</p>
        <p class="mt-0.5 text-[11px] leading-snug text-studio-muted">{copy.importDesc}</p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          data-testid="backup-pick-file-btn"
          disabled={busyImport}
          onclick={() => fileInput?.click()}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          <FileUp class="h-3.5 w-3.5 text-accent-cyan" />
          <span>{busyImport ? copy.importingButton : copy.pickFileButton}</span>
        </button>
        <button
          type="button"
          data-testid="backup-paste-toggle-btn"
          disabled={busyImport}
          onclick={() => {
            pasteOpen = !pasteOpen;
            storageBackupStore.clearError();
          }}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          <Upload class="h-3.5 w-3.5 text-accent-amber" />
          <span>{copy.pasteToggleButton}</span>
        </button>
      </div>
    </div>

    <input
      bind:this={fileInput}
      type="file"
      accept=".json,application/json"
      onchange={handleBackupFileChange}
      class="hidden"
    />

    <div class="space-y-1.5">
      <div class="flex items-center justify-between gap-2">
        <span class="text-xs font-medium text-studio-ink">{copy.modeLabel}</span>
        <span class="text-[11px] text-studio-subtle">{copy.modes[importMode].desc}</span>
      </div>
      <LiquidGlassSegment
        items={IMPORT_MODE_ITEMS}
        value={importMode}
        role="radiogroup"
        ariaLabel={copy.modeLabel}
        slotName="settings-backup-import-mode"
        accent="cyan"
        trackClass="gap-1 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        itemClass="flex items-center justify-center rounded-full px-3 py-1.5 text-center text-xs font-medium"
        onChange={(mode) => {
          importMode = mode;
          if (mode !== 'replace_all') pendingReplaceImport = null;
        }}
      >
        {#snippet item({ item: entry, active })}
          <span class={active ? 'text-studio-ink' : 'text-studio-muted'}>
            {copy.modes[entry.id].label}
          </span>
        {/snippet}
      </LiquidGlassSegment>
      {#if importMode === 'replace_all'}
        <p
          data-testid="backup-replace-warning"
          class="rounded-[var(--studio-radius-control)] border border-accent-amber/45 bg-accent-amber/10 px-3 py-2 text-[11px] leading-relaxed text-accent-amber"
        >
          {copy.replaceAllWarning}
        </p>
      {/if}
    </div>

    {#if pasteOpen}
      <div class="space-y-2.5 rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-studio-bg/90 p-3">
        <textarea
          rows="4"
          bind:value={pasteText}
          oninput={() => {
            storageBackupStore.clearFeedback();
          }}
          placeholder={copy.pastePlaceholder}
          class="w-full rounded-[6px] border border-[var(--studio-card-border)] bg-studio-surface p-2.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
        ></textarea>
        <div class="flex items-center justify-end gap-2">
          <button
            type="button"
            onclick={() => {
              pasteOpen = false;
              storageBackupStore.clearFeedback();
            }}
            class="studio-btn-secondary studio-focus-ring rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs text-studio-muted hover:text-studio-ink"
          >
            {copy.cancelButton}
          </button>
          <button
            type="button"
            data-testid="backup-import-confirm-btn"
            disabled={busyImport}
            onclick={() => void runImport(pasteText)}
            class="studio-btn-primary studio-focus-ring rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
          >
            {busyImport ? copy.importingButton : copy.importConfirmButton}
          </button>
        </div>
      </div>
    {/if}
  </div>

  {#if feedbackMessage}
    <div
      role="status"
      data-testid="backup-feedback-banner"
      class="flex items-center gap-2 rounded-[var(--studio-radius-inner)] border border-accent-cyan/40 bg-accent-cyan/10 px-3 py-2 text-xs text-studio-ink"
    >
      <Check class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
      <span>{feedbackMessage}</span>
    </div>
  {/if}

  {#if errorMessage}
    <p
      role="alert"
      class="rounded-[var(--studio-radius-inner)] border border-accent-rose/50 bg-accent-rose/10 px-3 py-2 text-xs text-accent-rose"
    >
      {errorMessage}
    </p>
  {/if}
</SectionCard>

<AppModal
  open={pendingReplaceImport !== null}
  onOpenChange={(next) => {
    if (!next && !busyImport && !replaceSubmitting) {
      pendingReplaceImport = null;
      replaceModalError = null;
    }
  }}
  title={copy.modes.replace_all.label}
  subtitle={copy.replaceAllWarning}
  tone="danger"
  closeDisabled={busyImport || replaceSubmitting}
  testId="backup-replace-confirm-modal"
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-amber" />
  {/snippet}

  {#if pendingReplaceImport}
    <div class="rounded-[var(--studio-radius-inner)] border border-accent-amber/40 bg-accent-amber/8 px-3 py-2 font-mono text-xs text-studio-ink">
      {pendingReplaceImport.fileName}
    </div>
  {/if}

  {#if replaceModalError}
    <div
      data-testid="backup-replace-modal-error"
      role="alert"
      class="flex items-start gap-2 rounded-[var(--studio-radius-inner)] border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-accent-rose"
    >
      <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
      <span>{replaceModalError}</span>
    </div>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      data-testid="backup-replace-cancel-btn"
      disabled={busyImport || replaceSubmitting}
      onclick={() => {
        pendingReplaceImport = null;
        replaceModalError = null;
      }}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface min-h-[44px] rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink sm:min-h-[32px]"
    >
      {copy.cancelButton}
    </button>
    <button
      type="button"
      data-testid="backup-replace-confirm-btn"
      aria-busy={busyImport || replaceSubmitting}
      disabled={busyImport || replaceSubmitting}
      onclick={() => void confirmPendingReplaceImport()}
      class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent sm:min-h-[32px]"
    >
      {#if busyImport || replaceSubmitting}
        <Loader2 class="h-3.5 w-3.5 animate-spin" />
      {/if}
      <span>{busyImport || replaceSubmitting ? copy.importingButton : copy.importConfirmButton}</span>
    </button>
  {/snippet}
</AppModal>
