<script lang="ts">
import { AlertTriangle, CheckCircle2, Copy, Download, FileJson, Upload } from '@lucide/svelte';
import { formatCommandError, i18nStore } from '../../lib/i18n';
import type { AiStore } from '../../lib/stores/ai.svelte';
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
let lastOpenKey = '';

let m = $derived(i18nStore.m.ai.importExport);

$effect(() => {
  if (!open) {
    lastOpenKey = '';
    return;
  }
  const key = `${mode}|${store.status.profiles.length}`;
  if (key === lastOpenKey) return;
  lastOpenKey = key;
  copiedNotice = false;
  localError = null;
  importSummary = null;

  if (mode === 'export') {
    void store.exportProfilesJson().then((exported) => {
      if (exported !== null) {
        jsonText = exported;
      }
    });
  } else {
    jsonText = '';
  }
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
  const blob = new Blob([jsonText], { type: 'application/json;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = 'mm3a-ai-profiles.json';
  anchor.click();
  URL.revokeObjectURL(url);
}

async function handleFileChange(event: Event): Promise<void> {
  const target = event.currentTarget as HTMLInputElement | null;
  const file = target?.files?.[0];
  if (!file) return;
  localError = null;
  importSummary = null;
  jsonText = await file.text();
  if (target) {
    target.value = '';
  }
}

async function handleImport(): Promise<void> {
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
  maxWidth="md"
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
