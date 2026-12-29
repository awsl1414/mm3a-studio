<script lang="ts">
import { Lock, ShieldCheck, Sparkles } from '@lucide/svelte';
import { studio } from '../lib/studio.svelte';

interface Props {
  compact?: boolean;
}

let { compact = false }: Props = $props();

let isCustom = $derived(studio.isCustomV2Full);

function toggleTrack(): void {
  void studio.switchFirmwareTrack(isCustom ? 'stock_1_2_5' : 'custom_v2_full');
}
</script>

{#if compact}
  <button
    type="button"
    onclick={toggleTrack}
    title="点击切换演示固件轨道（原厂 1.2.5 / 自制 v2-full）"
    class={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors ${
      isCustom
        ? 'border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan hover:bg-accent-cyan/15'
        : 'border-accent-amber/40 bg-accent-amber/10 text-accent-amber hover:bg-accent-amber/15'
    }`}
  >
    {#if isCustom}
      <Sparkles class="h-3 w-3 shrink-0" />
      <span>v2-full · 全解锁</span>
    {:else}
      <Lock class="h-3 w-3 shrink-0" />
      <span>原厂 1.2.5</span>
    {/if}
  </button>
{:else}
  <div
    class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-studio-border bg-studio-panel/90 px-3 py-2"
  >
    <div class="flex items-center gap-2.5 min-w-0">
      <div
        class={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border ${
          isCustom
            ? 'border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan'
            : 'border-accent-amber/40 bg-accent-amber/10 text-accent-amber'
        }`}
      >
        {#if isCustom}
          <ShieldCheck class="h-4 w-4" />
        {:else}
          <Lock class="h-4 w-4" />
        {/if}
      </div>
      <div class="min-w-0">
        <div class="flex items-center gap-1.5 text-xs font-semibold text-studio-ink truncate">
          <span>{studio.snapshot.firmware.displayLabel}</span>
        </div>
        <p class="text-[11px] text-studio-muted truncate">
          {studio.snapshot.firmware.btChip} · {studio.snapshot.firmware.ampChip}
        </p>
      </div>
    </div>

    <div
      class="inline-flex rounded-lg border border-studio-border bg-studio-bg p-0.5 text-[11px]"
      role="group"
      aria-label="演示固件轨道切换"
    >
      <button
        type="button"
        onclick={() => studio.switchFirmwareTrack('stock_1_2_5')}
        class={`rounded-md px-2 py-1 font-medium transition-colors ${
          !isCustom
            ? 'bg-accent-amber/20 text-accent-amber'
            : 'text-studio-muted hover:text-studio-ink'
        }`}
      >
        原厂 1.2.5
      </button>
      <button
        type="button"
        onclick={() => studio.switchFirmwareTrack('custom_v2_full')}
        class={`rounded-md px-2 py-1 font-medium transition-colors ${
          isCustom
            ? 'bg-accent-cyan/20 text-accent-cyan'
            : 'text-studio-muted hover:text-studio-ink'
        }`}
      >
        自制 v2-full
      </button>
    </div>
  </div>
{/if}
