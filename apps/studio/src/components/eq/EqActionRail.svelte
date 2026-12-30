<script lang="ts">
import {
  ArrowLeftRight,
  Bookmark,
  FileUp,
  Loader2,
  RotateCcw,
  Send,
  ShieldCheck,
  Trash2,
  Wand2,
} from '@lucide/svelte';
import { EQ_PRESETS } from '../../lib/constants';
import { deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';
import type { EqPreset } from '../../lib/types';
import PersistencePolicyControl from '../PersistencePolicyControl.svelte';
import { AppModal } from '../ui';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

interface Props {
  onOpenAutoEq: () => void;
  onOpenApo: () => void;
  onOpenPublish: () => void;
}

let { onOpenAutoEq, onOpenApo, onOpenPublish }: Props = $props();

let stashModalOpen = $state(false);
let stashNameInput = $state('');
let writing = $state(false);

let m = $derived(i18nStore.m);
let hasStashes = $derived(eqWorkbenchStore.stashes.length > 0);
let isAbViewingStash = $derived(eqWorkbenchStore.abActiveStashId !== null);
let isComparingDevice = $derived(eqWorkbenchStore.deviceCompareMode);

async function handlePresetChange(event: Event): Promise<void> {
  const next = (event.currentTarget as HTMLSelectElement).value as EqPreset;
  if (!deviceStore.canSwitchEqPreset) return;
  await deviceStore.setEqPreset(next);
  eqWorkbenchStore.syncFromDevice(
    deviceStore.snapshot.peqBands,
    deviceStore.snapshot.preGainDb,
    true,
  );
}

async function handleWrite(): Promise<void> {
  if (writing || !deviceStore.canEditPeq) return;
  writing = true;
  try {
    const persist = deviceStore.getSwitchPersistenceMode('peq_profile') === 'persistent';
    await eqWorkbenchStore.writeToDevice(persist);
  } finally {
    writing = false;
  }
}

function handleSaveStash(): void {
  const customName = stashNameInput.trim();
  const resolved = customName || m.eq.rail.stashDefaultName(eqWorkbenchStore.stashes.length + 1);
  eqWorkbenchStore.saveCurrentToStash(resolved);
  stashNameInput = '';
}
</script>

<aside
  data-testid="eq-action-rail"
  class="flex w-full shrink-0 flex-wrap items-center gap-2 rounded-xl border border-studio-border/80 bg-studio-surface/92 p-2.5 lg:w-[152px] xl:w-[164px] lg:flex-col lg:items-stretch"
>
  <!-- 内置参考预设 -->
  <div class="min-w-[120px] flex-1 space-y-1 lg:w-full lg:flex-none">
    <label for="eq-rail-preset" class="block px-0.5 text-[10px] font-semibold text-studio-subtle">
      {m.eq.rail.presetLabel}
    </label>
    <select
      id="eq-rail-preset"
      disabled={!deviceStore.canSwitchEqPreset}
      value={deviceStore.snapshot.eqPreset}
      onchange={handlePresetChange}
      class="studio-focus-ring studio-disabled-input w-full rounded-lg border border-studio-border bg-studio-bg px-2 py-1.5 text-[11px] font-medium text-studio-ink focus:border-accent-cyan/60 focus:outline-none"
    >
      {#each EQ_PRESETS as preset (preset.id)}
        <option value={preset.id} class="bg-studio-panel text-studio-ink">
          {m.common.eqPresets[preset.id].label}
        </option>
      {/each}
    </select>
  </div>

  <!-- 快捷操作组 -->
  <div class="flex flex-wrap items-center gap-1.5 lg:flex-col lg:items-stretch">
    <button
      type="button"
      onclick={() => eqWorkbenchStore.resetFlat()}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1.5 text-[11px] font-medium text-studio-muted hover:border-studio-border hover:bg-studio-elevated hover:text-studio-ink lg:justify-start"
    >
      <RotateCcw class="h-3.5 w-3.5 shrink-0 text-studio-subtle" />
      <span class="truncate">{m.eq.rail.reset}</span>
    </button>

    <!-- 设备 vs 草稿一键对比（无需先手动暂存） -->
    <button
      type="button"
      data-testid="eq-rail-compare-device"
      aria-pressed={isComparingDevice}
      onclick={() => eqWorkbenchStore.toggleDeviceVsDraftCompare()}
      class={`studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-medium lg:justify-between ${
        isComparingDevice
          ? 'border-accent-emerald/65 bg-accent-emerald/15 text-accent-emerald'
          : 'border-studio-border bg-studio-bg text-studio-ink hover:border-accent-emerald/50 hover:bg-studio-elevated'
      }`}
    >
      <span class="inline-flex min-w-0 items-center gap-1.5">
        <ArrowLeftRight
          class={`h-3.5 w-3.5 shrink-0 ${isComparingDevice ? 'text-accent-emerald' : 'text-studio-subtle'}`}
        />
        <span class="truncate">
          {isComparingDevice ? m.eq.proToolbar.compareDraft : m.eq.proToolbar.compareDevice}
        </span>
      </span>
      {#if eqWorkbenchStore.dirty && !isComparingDevice}
        <span
          class="h-1.5 w-1.5 shrink-0 rounded-full bg-accent-amber"
          aria-hidden="true"
        ></span>
      {/if}
    </button>

    <button
      type="button"
      onclick={() => (stashModalOpen = true)}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1.5 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/50 hover:bg-studio-elevated lg:justify-between"
    >
      <span class="inline-flex min-w-0 items-center gap-1.5">
        <Bookmark class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
        <span class="truncate">{m.eq.rail.stash}</span>
      </span>
      {#if hasStashes}
        <span class="rounded bg-accent-cyan/15 px-1.5 py-0.5 font-mono text-[9.5px] font-semibold text-accent-cyan tabular-nums">
          {eqWorkbenchStore.stashes.length}
        </span>
      {/if}
    </button>

    {#if hasStashes}
      <button
        type="button"
        onclick={() => eqWorkbenchStore.toggleAbCompare()}
        class={`studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-medium lg:justify-start ${
          isAbViewingStash
            ? 'border-accent-rose/65 bg-accent-rose/15 text-accent-rose'
            : 'border-studio-border bg-studio-bg text-studio-muted hover:text-studio-ink'
        }`}
      >
        <ArrowLeftRight class="h-3.5 w-3.5 shrink-0" />
        <span class="truncate">
          {isAbViewingStash ? m.eq.rail.abViewingStash : m.eq.rail.abCompare}
        </span>
      </button>
    {/if}

    <button
      type="button"
      onclick={onOpenAutoEq}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1.5 text-[11px] font-medium text-studio-ink hover:border-accent-amber/50 hover:bg-studio-elevated lg:justify-start"
    >
      <Wand2 class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
      <span class="truncate">{m.eq.rail.autoEq}</span>
    </button>

    <button
      type="button"
      onclick={onOpenApo}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1.5 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/50 hover:bg-studio-elevated lg:justify-start"
    >
      <FileUp class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
      <span class="truncate">{m.eq.rail.importExport}</span>
    </button>

    <button
      type="button"
      onclick={onOpenPublish}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1.5 text-[11px] font-medium text-studio-ink hover:border-accent-rose/50 hover:bg-studio-elevated lg:justify-start"
    >
      <Send class="h-3.5 w-3.5 shrink-0 text-accent-rose" />
      <span class="truncate">{m.eq.rail.upload}</span>
    </button>
  </div>

  <!-- 桌面端底部撑开间隔 -->
  <div class="hidden lg:block lg:flex-1"></div>

  <div class="flex items-center justify-center lg:w-full">
    <PersistencePolicyControl switchId="peq_profile" disabled={!deviceStore.canEditPeq} />
  </div>

  <!-- 未写入改动直观提示 -->
  {#if eqWorkbenchStore.dirty}
    <div
      class="hidden items-center justify-center gap-1.5 rounded-lg border border-accent-amber/35 bg-accent-amber/10 px-2 py-1 text-[10px] font-semibold text-accent-amber lg:flex"
    >
      <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-accent-amber"></span>
      <span class="truncate">{m.eq.workbench.dirtyBadge}</span>
    </div>
  {/if}

  <!-- 主 CTA：写入设备（dirty 时展示精致呼吸点） -->
  <button
    type="button"
    data-testid="eq-write-button"
    disabled={!deviceStore.canEditPeq || writing}
    onclick={() => void handleWrite()}
    class="studio-btn-primary studio-focus-ring studio-disabled-accent relative inline-flex min-h-9 shrink-0 items-center justify-center gap-1.5 rounded-xl border border-transparent bg-accent-amber px-3.5 py-2 text-xs font-semibold text-studio-on-accent lg:w-full"
  >
    {#if eqWorkbenchStore.dirty && !writing}
      <span
        class="eq-dirty-dot absolute -top-1 -right-1 h-2.5 w-2.5 rounded-full border border-studio-panel bg-accent-cyan"
        aria-hidden="true"
      ></span>
    {/if}
    {#if writing}
      <Loader2 class="h-3.5 w-3.5 animate-spin" />
    {:else}
      <ShieldCheck class="h-3.5 w-3.5" />
    {/if}
    <span>{m.eq.rail.write}</span>
  </button>
</aside>

<!-- 暂存槽位管理弹窗 -->
<AppModal
  open={stashModalOpen}
  onOpenChange={(open) => (stashModalOpen = open)}
  title={m.eq.rail.stashTitle}
  maxWidth="md"
>
  {#snippet icon()}
    <Bookmark class="h-4 w-4 text-accent-cyan" />
  {/snippet}

  <form
    onsubmit={(e) => {
      e.preventDefault();
      handleSaveStash();
    }}
    class="flex items-center gap-2"
  >
    <input
      type="text"
      bind:value={stashNameInput}
      placeholder={m.eq.rail.stashDefaultName(eqWorkbenchStore.stashes.length + 1)}
      class="min-w-0 flex-1 rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
    />
    <button
      type="submit"
      class="studio-focus-ring inline-flex shrink-0 items-center gap-1.5 rounded-xl bg-accent-cyan px-3 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
    >
      <Bookmark class="h-3.5 w-3.5" />
      <span>{m.eq.rail.stashSaveCurrent}</span>
    </button>
  </form>

  {#if eqWorkbenchStore.stashes.length === 0}
    <p class="rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4 text-center text-xs text-studio-muted">
      {m.eq.rail.stashEmpty}
    </p>
  {:else}
    <div class="max-h-72 space-y-2 overflow-y-auto pr-0.5">
      {#each eqWorkbenchStore.stashes as slot (slot.id)}
        <div
          class={`space-y-2 rounded-xl border p-2.5 ${
            eqWorkbenchStore.compareStashId === slot.id
              ? 'border-accent-rose/60 bg-accent-rose/8'
              : 'border-studio-border-soft bg-studio-bg/75'
          }`}
        >
          <div class="flex items-center justify-between gap-2">
            <div class="min-w-0">
              <div class="truncate text-xs font-semibold text-studio-ink">{slot.name}</div>
              <div class="font-mono text-[10px] text-studio-subtle tabular-nums">
                {m.eq.community.bandCountTag(slot.bands.filter((b) => b.enabled && b.filter_type !== 'Off').length)}
                · {m.eq.community.preGainTag(slot.preGainDb.toFixed(1))}
              </div>
            </div>
            <div class="flex shrink-0 items-center gap-1">
              <button
                type="button"
                onclick={() => {
                  eqWorkbenchStore.loadStash(slot.id);
                  stashModalOpen = false;
                }}
                class="rounded-lg border border-studio-border bg-studio-surface px-2 py-1 text-[11px] font-medium text-studio-ink transition-colors hover:border-accent-cyan/60 hover:text-accent-cyan"
              >
                {m.eq.rail.stashLoad}
              </button>
              <button
                type="button"
                onclick={() => eqWorkbenchStore.toggleCompareStash(slot.id)}
                class={`rounded-lg border px-2 py-1 text-[11px] font-medium transition-colors ${
                  eqWorkbenchStore.compareStashId === slot.id
                    ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
                    : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
                }`}
              >
                {m.eq.rail.stashCompare}
              </button>
              <button
                type="button"
                aria-label={`${m.eq.rail.stashDelete} ${slot.name}`}
                onclick={() => eqWorkbenchStore.deleteStash(slot.id)}
                class="rounded-lg border border-studio-border bg-studio-surface p-1 text-studio-subtle transition-colors hover:border-accent-rose/50 hover:text-accent-rose"
              >
                <Trash2 class="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          <MiniCurveSparkline
            bands={slot.bands}
            preGainDb={slot.preGainDb}
            sampleRateHz={deviceStore.snapshot.stream.sampleRateHz}
            height={44}
            accent={eqWorkbenchStore.compareStashId === slot.id ? 'rose' : 'cyan'}
            showBadges={false}
          />
        </div>
      {/each}
    </div>
  {/if}
</AppModal>
