<script lang="ts">
import {
  ArrowLeftRight,
  Bookmark,
  FileUp,
  Loader2,
  RotateCcw,
  ShieldCheck,
  Sparkles,
  Trash2,
  Wand2,
} from '@lucide/svelte';
import { MM3A_CURATED_PRESETS } from '../../lib/mm3a-peq-presets';
import { deviceStore, eqWorkbenchStore } from '../../lib/stores';
import { createActiveGate, useViewActive, useViewI18n } from '../../lib/view-active-context';
import PersistencePolicyControl from '../PersistencePolicyControl.svelte';
import { AppModal } from '../ui';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

interface Props {
  onOpenAutoEq: () => void;
  onOpenApo: () => void;
  onOpenPresets: () => void;
}

let { onOpenAutoEq, onOpenApo, onOpenPresets }: Props = $props();

let stashModalOpen = $state(false);
let stashNameInput = $state('');
let writing = $derived(eqWorkbenchStore.isWritingHardware);

const isViewActive = useViewActive();
const gate = createActiveGate(isViewActive);
const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let railState = $derived.by(
  gate(() => ({
    canWritePeqHardware: deviceStore.canWritePeqHardware,
    dirty: eqWorkbenchStore.dirty,
    stashes: eqWorkbenchStore.stashes,
    hasStashes: eqWorkbenchStore.stashes.length > 0,
    isAbViewingStash: eqWorkbenchStore.abActiveStashId !== null,
    compareStashId: eqWorkbenchStore.compareStashId,
    sampleRateHz: deviceStore.snapshot.stream.sampleRateHz,
  })),
);
let hasStashes = $derived(railState.hasStashes);
let isAbViewingStash = $derived(railState.isAbViewingStash);

async function handleWrite(): Promise<void> {
  if (writing || !deviceStore.canWritePeqHardware) return;
  const persist = deviceStore.getSwitchPersistenceMode('peq_profile') === 'persistent';
  await eqWorkbenchStore.writeToDevice(persist);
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
  class="flex w-full shrink-0 flex-wrap items-center gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-surface/92 p-2.5 lg:w-[148px] lg:flex-col lg:items-stretch lg:self-start xl:w-[158px]"
>
  <!-- 快捷操作组（零与顶栏/社区横幅重复的入口） -->
  <div class="flex flex-wrap items-center gap-1.5 lg:flex-col lg:items-stretch">
    <button
      type="button"
      data-testid="eq-rail-presets-btn"
      onclick={onOpenPresets}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/50 hover:bg-studio-elevated lg:justify-between"
    >
      <span class="inline-flex min-w-0 items-center gap-1.5">
        <Sparkles class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
        <span class="truncate">{m.eq.rail.curatedPresets}</span>
      </span>
      <span class="rounded-full bg-accent-cyan/15 px-1.5 py-0.5 font-mono text-[9.5px] font-semibold text-accent-cyan tabular-nums">
        {MM3A_CURATED_PRESETS.length}
      </span>
    </button>

    <button
      type="button"
      onclick={() => eqWorkbenchStore.resetFlat()}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-[11px] font-medium text-studio-muted hover:border-studio-muted/45 hover:bg-studio-elevated hover:text-studio-ink lg:justify-start"
    >
      <RotateCcw class="h-3.5 w-3.5 shrink-0 text-studio-subtle" />
      <span class="truncate">{m.eq.rail.reset}</span>
    </button>

    <button
      type="button"
      onclick={() => (stashModalOpen = true)}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/50 hover:bg-studio-elevated lg:justify-between"
    >
      <span class="inline-flex min-w-0 items-center gap-1.5">
        <Bookmark class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
        <span class="truncate">{m.eq.rail.stash}</span>
      </span>
      {#if hasStashes}
        <span class="rounded-full bg-accent-cyan/15 px-1.5 py-0.5 font-mono text-[9.5px] font-semibold text-accent-cyan tabular-nums">
          {railState.stashes.length}
        </span>
      {/if}
    </button>

    {#if hasStashes}
      <button
        type="button"
        onclick={() => eqWorkbenchStore.toggleAbCompare()}
        class={`studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-full border px-3 py-1.5 text-[11px] font-medium lg:justify-start ${
          isAbViewingStash
            ? 'border-accent-rose/65 bg-accent-rose/15 text-accent-rose'
            : 'border-[var(--studio-card-border)] bg-studio-bg text-studio-muted hover:text-studio-ink'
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
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-[11px] font-medium text-studio-ink hover:border-accent-amber/50 hover:bg-studio-elevated lg:justify-start"
    >
      <Wand2 class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
      <span class="truncate">{m.eq.rail.autoEq}</span>
    </button>

    <button
      type="button"
      onclick={onOpenApo}
      class="studio-btn-secondary studio-focus-ring inline-flex items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/50 hover:bg-studio-elevated lg:justify-start"
    >
      <FileUp class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
      <span class="truncate">{m.eq.rail.importExport}</span>
    </button>
  </div>

  <!-- 桌面端分区细线（紧凑贴合内容，无空白拉伸断层） -->
  <div class="hidden border-t border-studio-border-soft/80 lg:my-0.5 lg:block"></div>

  <div class="flex items-center justify-center lg:w-full">
    <PersistencePolicyControl switchId="peq_profile" disabled={!railState.canWritePeqHardware} />
  </div>

  <!-- 主 CTA：写入音箱（dirty 时展示精致呼吸点，不重复未写入文字徽章） -->
  <button
    type="button"
    data-testid="eq-write-button"
    disabled={!railState.canWritePeqHardware || writing}
    onclick={() => void handleWrite()}
    class="studio-btn-primary studio-focus-ring studio-disabled-accent relative inline-flex min-h-9 shrink-0 items-center justify-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent lg:w-full"
  >
    {#if railState.dirty && !writing}
      <span
        class={[
          'eq-dirty-dot absolute -top-1 -right-1 h-2.5 w-2.5 rounded-full border border-studio-panel bg-accent-cyan',
          isViewActive() && 'eq-dirty-dot-live',
        ]}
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
  onOpenChange={(open) => {
    stashModalOpen = open;
    if (!open) stashNameInput = '';
  }}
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
      placeholder={m.eq.rail.stashDefaultName(railState.stashes.length + 1)}
      class="min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
    />
    <button
      type="submit"
      class="studio-focus-ring inline-flex shrink-0 items-center gap-1.5 rounded-full bg-accent-cyan px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
    >
      <Bookmark class="h-3.5 w-3.5" />
      <span>{m.eq.rail.stashSaveCurrent}</span>
    </button>
  </form>

  {#if railState.stashes.length === 0}
    <p class="rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/70 p-4 text-center text-xs text-studio-muted">
      {m.eq.rail.stashEmpty}
    </p>
  {:else}
    <div class="max-h-72 space-y-2 overflow-x-hidden overflow-y-auto pr-0.5">
      {#each railState.stashes as slot (slot.id)}
        <div
          class={`space-y-2 rounded-[var(--studio-radius-inner)] border p-2.5 ${
            railState.compareStashId === slot.id
              ? 'border-accent-rose/60 bg-accent-rose/8'
              : 'border-[var(--studio-card-border-soft)] bg-studio-bg/75'
          }`}
        >
          <div class="flex items-center justify-between gap-2">
            <div class="min-w-0">
              <div
                class="line-clamp-2 break-words text-xs font-semibold leading-snug text-studio-ink"
                title={slot.name}
              >
                {slot.name}
              </div>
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
                class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-ink transition-colors hover:border-accent-cyan/60 hover:text-accent-cyan"
              >
                {m.eq.rail.stashLoad}
              </button>
              <button
                type="button"
                onclick={() => eqWorkbenchStore.toggleCompareStash(slot.id)}
                class={`rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  railState.compareStashId === slot.id
                    ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
                    : 'border-[var(--studio-card-border)] bg-studio-surface text-studio-muted hover:text-studio-ink'
                }`}
              >
                {m.eq.rail.stashCompare}
              </button>
              <button
                type="button"
                aria-label={`${m.eq.rail.stashDelete} ${slot.name}`}
                onclick={() => eqWorkbenchStore.deleteStash(slot.id)}
                class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface p-1.5 text-studio-subtle transition-colors hover:border-accent-rose/50 hover:text-accent-rose"
              >
                <Trash2 class="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          <MiniCurveSparkline
            bands={slot.bands}
            preGainDb={slot.preGainDb}
            sampleRateHz={railState.sampleRateHz}
            height={44}
            accent={railState.compareStashId === slot.id ? 'rose' : 'cyan'}
            showBadges={false}
          />
        </div>
      {/each}
    </div>
  {/if}
</AppModal>
