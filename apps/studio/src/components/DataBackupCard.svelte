<script lang="ts">
import {
  Check,
  DatabaseBackup,
  Download,
  FileUp,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Upload,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { formatCommandError } from '../lib/i18n';
import { deviceStore, i18nStore } from '../lib/stores';
import { normalizeCommandError } from '../lib/transport';
import type { MaintenanceReportDto, StorageImportMode, StorageImportReportDto } from '../lib/types';
import { KeyValueRow, LiquidGlassSegment, SectionCard, SettingRow } from './ui';

const IMPORT_MODE_ITEMS: ReadonlyArray<{ id: StorageImportMode }> = [
  { id: 'merge_keep_newer' },
  { id: 'replace_all' },
];

let importMode = $state<StorageImportMode>('merge_keep_newer');
let pasteOpen = $state(false);
let pasteText = $state('');
let busyExport = $state(false);
let busyImport = $state(false);
let busyMaintenance = $state(false);
let maintenanceReport = $state.raw<MaintenanceReportDto | null>(null);
let feedbackMessage = $state<string | null>(null);
let errorMessage = $state<string | null>(null);
let fileInput: HTMLInputElement | null = null;

let m = $derived(i18nStore.m);
let copy = $derived(m.settings.backup);
let maintenanceCopy = $derived(copy.maintenance);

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

async function refreshMaintenanceReport(): Promise<void> {
  const transport = deviceStore.getTransport();
  if (!transport?.storageGetMaintenanceReport) return;
  try {
    maintenanceReport = await transport.storageGetMaintenanceReport();
  } catch (err) {
    errorMessage = formatCommandError(normalizeCommandError(err), m, i18nStore.locale);
  }
}

onMount(() => {
  let disposed = false;
  let unlisten: (() => void) | null = null;

  void refreshMaintenanceReport();
  const transport = deviceStore.getTransport();
  if (transport?.subscribeStorageChanged) {
    void transport
      .subscribeStorageChanged(() => {
        if (!disposed) {
          void refreshMaintenanceReport();
        }
      })
      .then((cleanup) => {
        if (disposed) {
          cleanup();
        } else {
          unlisten = cleanup;
        }
      });
  }

  return () => {
    disposed = true;
    unlisten?.();
  };
});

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

function triggerJsonDownload(jsonText: string): string {
  const dateStamp = new Date().toISOString().slice(0, 10);
  const fileName = `mm3a-studio-backup-${dateStamp}.json`;
  if (typeof document !== 'undefined' && typeof URL !== 'undefined') {
    const blob = new Blob([jsonText], { type: 'application/json;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = fileName;
    link.style.display = 'none';
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1_000);
  }
  return fileName;
}

async function handleExport(): Promise<void> {
  const transport = deviceStore.getTransport();
  if (!transport?.storageExportBundleJson || busyExport) return;
  busyExport = true;
  feedbackMessage = null;
  errorMessage = null;
  try {
    const jsonText = await transport.storageExportBundleJson();
    const fileName = triggerJsonDownload(jsonText);
    feedbackMessage = copy.exportSuccess(fileName);
  } catch (err) {
    errorMessage = formatCommandError(normalizeCommandError(err), m, i18nStore.locale);
  } finally {
    busyExport = false;
  }
}

async function runImport(rawJson: string): Promise<void> {
  const trimmed = rawJson.trim();
  if (!trimmed) {
    errorMessage = copy.emptyInputError;
    return;
  }
  const transport = deviceStore.getTransport();
  if (!transport?.storageImportBundleJson || busyImport) return;
  busyImport = true;
  feedbackMessage = null;
  errorMessage = null;
  try {
    const report = await transport.storageImportBundleJson(trimmed, importMode);
    feedbackMessage = copy.importSuccess(formatReportSummary(report));
    pasteText = '';
    pasteOpen = false;
    await refreshMaintenanceReport();
  } catch (err) {
    errorMessage = formatCommandError(normalizeCommandError(err), m, i18nStore.locale);
  } finally {
    busyImport = false;
  }
}

async function handleRunMaintenance(): Promise<void> {
  const transport = deviceStore.getTransport();
  if (!transport?.storageRunMaintenanceNow || busyMaintenance) return;
  busyMaintenance = true;
  feedbackMessage = null;
  errorMessage = null;
  try {
    const report = await transport.storageRunMaintenanceNow(true);
    maintenanceReport = report;
    feedbackMessage =
      report.bytesFreed > 0
        ? maintenanceCopy.cleanSuccessFreed(formatBytes(report.bytesFreed))
        : maintenanceCopy.cleanSuccessCompact;
  } catch (err) {
    errorMessage = formatCommandError(normalizeCommandError(err), m, i18nStore.locale);
  } finally {
    busyMaintenance = false;
  }
}

function handleBackupFileChange(event: Event): void {
  const input = event.currentTarget as HTMLInputElement | null;
  const file = input?.files?.[0];
  if (input) {
    input.value = '';
  }
  if (!file) return;
  void file.text().then((text) => runImport(text));
}
</script>

<SectionCard
  headingLevel="h2"
  title={copy.title}
  subtitle={copy.subtitle}
  class="space-y-4"
  testId="data-backup-card"
>
  {#snippet icon()}
    <div
      class="flex h-9 w-9 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
    >
      <DatabaseBackup class="h-4 w-4" />
    </div>
  {/snippet}

  <div
    class="flex items-start gap-2.5 rounded-xl border border-accent-cyan/25 bg-accent-cyan/8 px-3.5 py-2.5 text-xs text-studio-ink"
  >
    <ShieldCheck class="mt-0.5 h-4 w-4 shrink-0 text-accent-cyan" />
    <p class="leading-relaxed text-studio-muted">{copy.privacyNote}</p>
  </div>

  <!-- 存储健康与缓存整理 -->
  <div
    data-testid="storage-maintenance-panel"
    class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-surface p-3.5"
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
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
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
      <div class="space-y-2 rounded-lg border border-studio-border-soft/70 bg-studio-bg/60 px-3 py-2.5">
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
        class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl bg-accent-cyan px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent"
      >
        <Download class="h-3.5 w-3.5" />
        <span>{busyExport ? copy.exportingButton : copy.exportButton}</span>
      </button>
    {/snippet}
  </SettingRow>

  <!-- 恢复策略与导入入口 -->
  <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-surface p-3.5">
    <SettingRow surface="plain" title={copy.importTitle} description={copy.importDesc}>
      {#snippet control()}
        <button
          type="button"
          data-testid="backup-pick-file-btn"
          disabled={busyImport}
          onclick={() => fileInput?.click()}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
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
            errorMessage = null;
          }}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          <Upload class="h-3.5 w-3.5 text-accent-amber" />
          <span>{copy.pasteToggleButton}</span>
        </button>
      {/snippet}
    </SettingRow>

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
        trackClass="gap-1 p-1"
        itemClass="rounded-lg px-3 py-1.5 text-xs font-medium"
        onChange={(mode) => {
          importMode = mode;
        }}
      >
        {#snippet item({ item: entry, active })}
          <span class={active ? 'text-studio-ink' : 'text-studio-muted'}>
            {copy.modes[entry.id].label}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>

    {#if pasteOpen}
      <div class="space-y-2.5 rounded-xl border border-accent-cyan/35 bg-studio-bg/90 p-3">
        <textarea
          rows="4"
          bind:value={pasteText}
          oninput={() => {
            errorMessage = null;
          }}
          placeholder={copy.pastePlaceholder}
          class="w-full rounded-xl border border-studio-border bg-studio-surface p-2.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
        ></textarea>
        <div class="flex items-center justify-end gap-2">
          <button
            type="button"
            onclick={() => {
              pasteOpen = false;
              errorMessage = null;
            }}
            class="studio-btn-secondary studio-focus-ring rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs text-studio-muted hover:text-studio-ink"
          >
            {copy.cancelButton}
          </button>
          <button
            type="button"
            data-testid="backup-import-confirm-btn"
            disabled={busyImport}
            onclick={() => void runImport(pasteText)}
            class="studio-btn-primary studio-focus-ring rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent"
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
      class="flex items-center gap-2 rounded-xl border border-accent-cyan/40 bg-accent-cyan/10 px-3 py-2 text-xs text-studio-ink"
    >
      <Check class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
      <span>{feedbackMessage}</span>
    </div>
  {/if}

  {#if errorMessage}
    <p
      role="alert"
      class="rounded-xl border border-accent-rose/50 bg-accent-rose/10 px-3 py-2 text-xs text-accent-rose"
    >
      {errorMessage}
    </p>
  {/if}
</SectionCard>
