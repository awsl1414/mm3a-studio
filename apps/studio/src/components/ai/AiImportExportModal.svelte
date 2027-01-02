<script lang="ts">
import { AlertTriangle, CheckCircle2, Copy, Download, FileJson, Upload } from '@lucide/svelte';
import { untrack } from 'svelte';
import { formatCommandError, i18nStore } from '../../lib/i18n';
import type { AiStore } from '../../lib/stores/ai.svelte';
import { downloadTextFile } from '../../lib/utils/file-download';
import AppModal from '../ui/AppModal.svelte';
import StatusBanner from '../ui/StatusBanner.svelte';

interface Props {
  open: boolean;
  mode: 'import' | 'export';
  store: AiStore;
  onOpenChange: (open: boolean) => void;
}

let { open, mode, store, onOpenChange }: Props = $props();

let jsonText = $state('');
let copiedNotice = $state(false);
let localError = $state<string | null>(null);
let importSummary = $state<{ imported: number; skipped: number } | null>(null);
let fileInputEl = $state<HTMLInputElement | null>(null);
let lastOpenModeKey = '';

let m = $derived(i18nStore.m.ai.importExport);

// 打开或切换 mode 时重置反馈，避免导入导致 profiles.length 变化时误清 importSummary。
$effect(() => {
  if (!open) {
    lastOpenModeKey = '';
    return;
  }
  const key = mode;
  if (key === lastOpenModeKey) return;
  lastOpenModeKey = key;
  untrack(() => {
    store.clearError();
    copiedNotice = false;
    localError = null;
    importSummary = null;
    jsonText = '';
  });
});

// 导出视图独立同步最新 profiles JSON，与导入结果摘要完全解耦。
$effect(() => {
  if (!open || mode !== 'export') return;
  void store.status.profiles;
  let cancelled = false;
  untrack(() => {
    void store.exportProfilesJson().then((exported) => {
      if (!cancelled && exported !== null) {
        jsonText = exported;
      }
    });
  });
  return () => {
    cancelled = true;
  };
});

async function handleCopy(): Promise<void> {
  if (!jsonText.trim()) return;
  try {
    await navigator.clipboard.writeText(jsonText);
    copiedNotice = true;
  } catch {
    copiedNotice = false;
  }
}

function handleDownload(): void {
  if (!jsonText.trim()) return;
  downloadTextFile(jsonText, 'mm3a-ai-profiles.json', 'application/json;charset=utf-8');
}

async function handleFileChange(event: Event): Promise<void> {
  const target = event.currentTarget as HTMLInputElement | null;
  const file = target?.files?.[0];
  if (!file) return;
  localError = null;
  importSummary = null;
  try {
    jsonText = await file.text();
  } catch (err) {
    localError = err instanceof Error ? err.message : m.emptyJsonError;
  } finally {
    if (target) {
      target.value = '';
    }
  }
}

async function handleImport(): Promise<void> {
  if (store.saving) return;
  localError = null;
  importSummary = null;
  const trimmed = jsonText.trim();
  if (!trimmed) {
    localError = m.emptyJsonError;
    return;
  }
  const result = await store.importProfilesJson(trimmed);
  if (result) {
    importSummary = {
      imported: result.importedCount,
      skipped: result.skippedCount,
    };
  }
}

let storeErrorText = $derived(
  store.lastError ? formatCommandError(store.lastError, i18nStore.m, i18nStore.locale) : null,
);
</script>

<AppModal
  {open}
  {onOpenChange}
  title={mode === 'export' ? m.exportTitle : m.importTitle}
  subtitle={mode === 'export' ? m.exportSubtitle : m.importSubtitle}
  maxWidth="lg"
  closeDisabled={store.saving}
>
  {#snippet icon()}
    <div
      class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan"
    >
      <FileJson class="h-4 w-4" />
    </div>
  {/snippet}

  {#if mode === 'import'}
    <div class="flex items-center justify-between gap-2">
      <input
        bind:this={fileInputEl}
        type="file"
        accept=".json,application/json"
        class="hidden"
        onchange={(e) => void handleFileChange(e)}
      />
      <button
        type="button"
        onclick={() => fileInputEl?.click()}
        class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
      >
        <Upload class="h-3.5 w-3.5 text-accent-cyan" />
        {m.pickFileButton}
      </button>
    </div>
  {/if}

  <textarea
    rows="10"
    readonly={mode === 'export'}
    bind:value={jsonText}
    placeholder={m.jsonPlaceholder}
    class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-elevated p-3 font-mono text-[11px] leading-relaxed text-studio-ink placeholder:font-sans placeholder:text-studio-muted/70 focus:border-accent-cyan focus:outline-none"
  ></textarea>

  {#if copiedNotice}
    <StatusBanner variant="info" compact>
      {#snippet icon()}
        <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      {m.copiedNotice}
    </StatusBanner>
  {/if}

  {#if importSummary}
    <StatusBanner variant="info" compact>
      {#snippet icon()}
        <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      {m.importResultNotice(String(importSummary.imported), String(importSummary.skipped))}
    </StatusBanner>
  {/if}

  {#if localError || storeErrorText}
    <StatusBanner variant="danger" compact>
      {#snippet icon()}
        <AlertTriangle class="mt-0.5 h-4 w-4 text-accent-rose" />
      {/snippet}
      {localError ?? storeErrorText}
    </StatusBanner>
  {/if}

  {#snippet footer()}
    {#if mode === 'export'}
      <button
        type="button"
        onclick={() => void handleCopy()}
        class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:border-accent-cyan/60"
      >
        <Copy class="h-3.5 w-3.5 text-accent-cyan" />
        {m.copyJsonButton}
      </button>
      <button
        type="button"
        onclick={handleDownload}
        class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-full bg-accent-cyan px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
      >
        <Download class="h-3.5 w-3.5" />
        {m.downloadJsonButton}
      </button>
    {:else}
      <button
        type="button"
        disabled={store.saving}
        onclick={() => onOpenChange(false)}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
      >
        {m.closeButton}
      </button>
      <button
        type="button"
        disabled={store.saving}
        onclick={() => void handleImport()}
        class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
      >
        <Upload class="h-3.5 w-3.5" />
        {store.saving ? m.importingButton : m.importConfirmButton}
      </button>
    {/if}
  {/snippet}
</AppModal>
