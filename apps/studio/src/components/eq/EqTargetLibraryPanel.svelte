<script lang="ts">
import { Check, Eye, EyeOff, FileUp, Loader2, Search, Trash2 } from '@lucide/svelte';
import { eqWorkbenchStore } from '../../lib/stores';
import type { TargetCurveItem } from '../../lib/types';
import { useViewI18n } from '../../lib/view-active-context';

interface Props {
  open: boolean;
}

let { open }: Props = $props();

let searchQuery = $state('');
let fileInput: HTMLInputElement | null = $state(null);
let uploadError = $state<string | null>(null);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

function filterTargets(items: readonly TargetCurveItem[], query: string): TargetCurveItem[] {
  const q = query.trim().toLowerCase();
  if (!q) return [...items];
  return items.filter(
    (item) =>
      item.name.toLowerCase().includes(q) ||
      (item.tags?.some((t) => t.toLowerCase().includes(q)) ?? false),
  );
}

let standardItems = $derived(filterTargets(eqWorkbenchStore.standardTargets, searchQuery));
let officialItems = $derived(filterTargets(eqWorkbenchStore.officialTargets, searchQuery));
let customItems = $derived(filterTargets(eqWorkbenchStore.customTargets, searchQuery));

let totalVisibleCount = $derived(standardItems.length + officialItems.length + customItems.length);

function triggerUpload(): void {
  uploadError = null;
  fileInput?.click();
}

async function handleFileChange(event: Event): Promise<void> {
  const input = event.currentTarget as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  try {
    const text = await file.text();
    const displayName = file.name.replace(/\.(csv|txt|frd)$/i, '');
    eqWorkbenchStore.importCustomTargetFile(displayName, text);
    uploadError = null;
  } catch (err) {
    uploadError = err instanceof Error ? err.message : m.eq.targetLibrary.parseCurveFileError;
  }
  input.value = '';
}

function toggleTarget(id: string): void {
  if (eqWorkbenchStore.selectedTargetId === id) {
    eqWorkbenchStore.selectTargetCurve(null);
  } else {
    eqWorkbenchStore.selectTargetCurve(id);
  }
}

const CURVE_TOGGLES: ReadonlyArray<{
  key: 'original' | 'equalized' | 'peqOnly' | 'target' | 'stash';
  swatchVar: string;
}> = [
  { key: 'original', swatchVar: 'var(--eq-curve-original)' },
  { key: 'equalized', swatchVar: 'var(--eq-curve-equalized)' },
  { key: 'peqOnly', swatchVar: 'var(--eq-curve-peq)' },
  { key: 'target', swatchVar: 'var(--eq-curve-target)' },
  { key: 'stash', swatchVar: 'var(--eq-curve-stash)' },
];

function curveLabel(key: 'original' | 'equalized' | 'peqOnly' | 'target' | 'stash'): string {
  switch (key) {
    case 'original':
      return m.eq.targetLibrary.curveOriginal;
    case 'equalized':
      return m.eq.targetLibrary.curveEqualized;
    case 'peqOnly':
      return m.eq.targetLibrary.curvePeqOnly;
    case 'target':
      return m.eq.targetLibrary.curveTarget;
    case 'stash':
      return m.eq.targetLibrary.curveStash;
  }
}
</script>

{#if open}
  <aside
    data-testid="eq-target-panel"
    class="eq-target-drawer flex w-full shrink-0 flex-col gap-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface/92 p-3 lg:w-52 xl:w-56 2xl:w-60"
  >
    <div class="flex items-center justify-between gap-2">
      <h3 class="truncate text-xs font-semibold text-studio-ink">
        {m.eq.targetLibrary.title}
      </h3>
      <button
        type="button"
        onclick={triggerUpload}
        class="inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1 text-[10.5px] font-medium text-studio-ink transition-colors hover:border-accent-cyan/50 hover:text-accent-cyan"
      >
        <FileUp class="h-3 w-3 text-accent-cyan" />
        <span>{m.eq.targetLibrary.uploadButton}</span>
      </button>
      <input
        bind:this={fileInput}
        type="file"
        accept=".csv,.txt,.frd"
        onchange={handleFileChange}
        class="hidden"
      />
    </div>

    <div class="relative">
      <Search
        class="pointer-events-none absolute top-1/2 left-2.5 h-3 w-3 -translate-y-1/2 text-studio-subtle"
      />
      <input
        type="search"
        bind:value={searchQuery}
        placeholder={m.eq.targetLibrary.searchPlaceholder}
        class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg py-1.5 pr-2.5 pl-7 text-[11px] text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
      />
    </div>

    {#if uploadError}
      <p role="alert" class="rounded-[var(--studio-radius-control)] bg-accent-rose/12 px-2 py-1 text-[10.5px] text-accent-rose">
        {uploadError}
      </p>
    {/if}

    <div class="max-h-56 space-y-2.5 overflow-x-hidden overflow-y-auto pr-0.5 lg:max-h-[268px]">
      <!-- 声学参考 -->
      {#if standardItems.length > 0}
        <div class="space-y-1">
          <div class="px-1 text-[10px] font-semibold text-studio-subtle">
            {m.eq.targetLibrary.groupStandard}
          </div>
          {#each standardItems as item (item.id)}
            <button
              type="button"
              title={item.name}
              onclick={() => toggleTarget(item.id)}
              class={`flex w-full items-center justify-between gap-2 rounded-[var(--studio-radius-control)] border px-2 py-1.5 text-left text-[11px] transition-colors ${
                eqWorkbenchStore.selectedTargetId === item.id
                  ? 'border-accent-emerald/55 bg-accent-emerald/12 font-medium text-accent-emerald'
                  : 'border-transparent bg-studio-bg/60 text-studio-muted hover:bg-studio-elevated hover:text-studio-ink'
              }`}
            >
              <span class="line-clamp-2 min-w-0 flex-1 break-words leading-snug">{item.name}</span>
              {#if eqWorkbenchStore.selectedTargetId === item.id}
                <Check class="h-3 w-3 shrink-0" />
              {/if}
            </button>
          {/each}
        </div>
      {/if}

      <!-- 官方目标 -->
      {#if eqWorkbenchStore.officialCatalogLoading}
        <div class="flex items-center gap-1.5 px-1 py-1 text-[11px] text-studio-subtle">
          <Loader2 class="h-3 w-3 animate-spin text-accent-cyan" />
          <span>{m.eq.targetLibrary.loadingOfficial}</span>
        </div>
      {:else if officialItems.length > 0}
        <div class="space-y-1">
          <div class="px-1 text-[10px] font-semibold text-studio-subtle">
            {m.eq.targetLibrary.groupOfficial}
          </div>
          {#each officialItems as item (item.id)}
            <button
              type="button"
              title={item.name}
              onclick={() => toggleTarget(item.id)}
              class={`flex w-full items-center justify-between gap-2 rounded-[var(--studio-radius-control)] border px-2 py-1.5 text-left text-[11px] transition-colors ${
                eqWorkbenchStore.selectedTargetId === item.id
                  ? 'border-accent-emerald/55 bg-accent-emerald/12 font-medium text-accent-emerald'
                  : 'border-transparent bg-studio-bg/60 text-studio-muted hover:bg-studio-elevated hover:text-studio-ink'
              }`}
            >
              <span class="line-clamp-2 min-w-0 flex-1 break-words leading-snug">{item.name}</span>
              {#if eqWorkbenchStore.selectedTargetId === item.id}
                <Check class="h-3 w-3 shrink-0" />
              {/if}
            </button>
          {/each}
        </div>
      {/if}

      <!-- 我的曲线 -->
      {#if customItems.length > 0}
        <div class="space-y-1">
          <div class="px-1 text-[10px] font-semibold text-studio-subtle">
            {m.eq.targetLibrary.groupMine}
          </div>
          {#each customItems as item (item.id)}
            <div
              class={`flex items-center gap-1 rounded-[var(--studio-radius-control)] border pr-1 transition-colors ${
                eqWorkbenchStore.selectedTargetId === item.id
                  ? 'border-accent-emerald/55 bg-accent-emerald/12'
                  : 'border-transparent bg-studio-bg/60 hover:bg-studio-elevated'
              }`}
            >
              <button
                type="button"
                title={item.name}
                onclick={() => toggleTarget(item.id)}
                class={`flex min-w-0 flex-1 items-center justify-between gap-1.5 px-2 py-1.5 text-left text-[11px] ${
                  eqWorkbenchStore.selectedTargetId === item.id
                    ? 'font-medium text-accent-emerald'
                    : 'text-studio-muted hover:text-studio-ink'
                }`}
              >
                <span class="line-clamp-2 min-w-0 flex-1 break-words leading-snug">{item.name}</span>
                {#if eqWorkbenchStore.selectedTargetId === item.id}
                  <Check class="h-3 w-3 shrink-0" />
                {/if}
              </button>
              <button
                type="button"
                onclick={() => eqWorkbenchStore.removeCustomTarget(item.id)}
                aria-label={`${m.eq.rail.stashDelete} ${item.name}`}
                class="rounded-full p-1 text-studio-subtle hover:bg-studio-surface hover:text-accent-rose"
              >
                <Trash2 class="h-3 w-3" />
              </button>
            </div>
          {/each}
        </div>
      {/if}

      {#if !eqWorkbenchStore.officialCatalogLoading && totalVisibleCount === 0}
        <p class="rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-bg/60 p-2.5 text-center text-[11px] leading-relaxed text-studio-subtle">
          {m.eq.targetLibrary.emptyTargets}
        </p>
      {/if}
    </div>

    <!-- 叠加曲线开关区 -->
    <div class="space-y-1.5 border-t border-studio-border-soft pt-2.5">
      <div class="px-1 text-[10px] font-semibold text-studio-subtle">
        {m.eq.targetLibrary.curvesTitle}
      </div>
      <div class="grid grid-cols-2 gap-1 lg:grid-cols-1">
        {#each CURVE_TOGGLES as item (item.key)}
          <button
            type="button"
            onclick={() => eqWorkbenchStore.toggleCurveVisibility(item.key)}
            class={`studio-focus-ring flex items-center justify-between gap-2 rounded-[var(--studio-radius-control)] border px-2 py-1 text-[11px] transition-colors ${
              eqWorkbenchStore.curveVisibility[item.key]
                ? 'border-[var(--studio-card-border)] bg-studio-bg text-studio-ink'
                : 'border-transparent bg-studio-bg/50 text-studio-disabled hover:text-studio-muted'
            }`}
          >
            <span class="flex min-w-0 items-center gap-1.5">
              <span
                class="h-2.5 w-1 shrink-0 rounded-full"
                style={`background:${item.swatchVar};`}
              ></span>
              <span class="truncate">{curveLabel(item.key)}</span>
            </span>
            {#if eqWorkbenchStore.curveVisibility[item.key]}
              <Eye class="h-3 w-3 shrink-0 text-studio-muted" />
            {:else}
              <EyeOff class="h-3 w-3 shrink-0 text-studio-subtle" />
            {/if}
          </button>
        {/each}
      </div>
    </div>
  </aside>
{/if}
