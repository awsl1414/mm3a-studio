<script lang="ts">
import { Plus, Settings2, SlidersHorizontal } from '@lucide/svelte';
import { deviceStore, otaStore } from '../../lib/stores';
import {
  countActiveQuickPeqBands,
  exceedsQuickPeqBandLimit,
  type QuickPeqProfile,
} from '../../lib/stores/quick-peq.svelte';
import { useViewI18n } from '../../lib/view-active-context';

export interface QuickPeqRow {
  profile: QuickPeqProfile;
  active: boolean;
  pending: boolean;
}

interface Props {
  rows: readonly QuickPeqRow[];
  quickPeqCount: number;
  quickPeqEmpty: boolean;
  canWritePeqHardware: boolean;
  isOtaLocked?: boolean;
  isMobileFormFactor: boolean;
  onOpenManager: (tab: 'workbench' | 'curated' | 'favorites') => void;
  onApplyProfile: (profile: QuickPeqProfile) => void;
  onEditInWorkbench: (profile: QuickPeqProfile) => void;
}

let {
  rows,
  quickPeqCount,
  quickPeqEmpty,
  canWritePeqHardware,
  isOtaLocked = false,
  isMobileFormFactor,
  onOpenManager,
  onApplyProfile,
  onEditInWorkbench,
}: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let effectiveOtaLocked = $derived(isOtaLocked || otaStore.isOtaLocked);
let hardwareBandLimit = $derived(deviceStore.snapshot.capabilities.max_peq_bands);
let decoratedRows = $derived(
  rows.map((row) => {
    const activeBands = countActiveQuickPeqBands(row.profile);
    const exceedsBandLimit =
      canWritePeqHardware && exceedsQuickPeqBandLimit(row.profile, hardwareBandLimit);
    return {
      ...row,
      activeBands,
      exceedsBandLimit,
      applyDisabled: row.pending || effectiveOtaLocked || exceedsBandLimit,
    };
  }),
);
</script>

<div class="mt-3 border-t border-studio-border-soft pt-3">
  <div class="mb-2 flex items-center justify-between gap-2">
    <div class="flex min-w-0 items-center gap-1.5">
      <span class="truncate text-[11px] font-semibold text-studio-ink">
        {m.console.quickPeq.sectionTitle}
      </span>
      {#if quickPeqCount > 0}
        <span class="rounded-full bg-studio-panel px-1.5 py-0.5 font-mono text-[10px] text-studio-subtle tabular-nums">
          {quickPeqCount}
        </span>
      {/if}
    </div>
    <button
      type="button"
      data-testid="console-quick-peq-manage-btn"
      onclick={() => onOpenManager(quickPeqCount === 0 ? 'workbench' : 'curated')}
      class="studio-btn-secondary studio-focus-ring inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-panel px-2.5 py-1 text-[10.5px] font-medium text-studio-muted hover:text-studio-ink"
    >
      <Settings2 class="h-3 w-3" />
      <span>{m.console.quickPeq.manageButton}</span>
    </button>
  </div>

  {#if quickPeqEmpty}
    <button
      type="button"
      onclick={() => onOpenManager('workbench')}
      class="studio-focus-ring flex w-full items-center justify-center gap-1.5 rounded-[var(--studio-radius-control)] border border-dashed border-[var(--studio-card-border)] bg-studio-panel/60 px-3 py-2 text-[11px] font-medium text-studio-muted transition-colors hover:border-accent-cyan/50 hover:text-accent-cyan"
    >
      <Plus class="h-3.5 w-3.5" />
      <span>{m.console.quickPeq.emptyAddButton}</span>
    </button>
  {:else}
    <div
      class={isMobileFormFactor
        ? 'flex snap-x snap-proximity gap-2 overflow-x-auto overscroll-x-contain pb-1'
        : 'grid grid-cols-2 gap-1.5'}
    >
      {#each decoratedRows as { profile, active, activeBands, exceedsBandLimit, applyDisabled } (profile.id)}
        <div
          data-testid="console-quick-peq-item"
          class={`flex min-w-0 items-center rounded-full border transition-colors ${
            isMobileFormFactor ? 'min-h-[44px] shrink-0 snap-center' : ''
          } ${
            active
              ? 'border-accent-cyan/55 bg-accent-cyan/14 text-accent-cyan'
              : exceedsBandLimit
                ? 'border-accent-amber/40 bg-studio-panel text-studio-muted'
                : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-ink hover:border-studio-muted/50'
          }`}
        >
          <button
            type="button"
            data-testid="console-quick-peq-apply-btn"
            disabled={applyDisabled}
            title={effectiveOtaLocked
              ? m.console.quickPeq.otaLockedTooltip
              : exceedsBandLimit
                ? m.console.quickPeq.bandLimitExceededHint(activeBands, hardwareBandLimit)
                : canWritePeqHardware
                  ? m.console.quickPeq.applyTooltip(profile.name)
                  : m.console.quickPeq.previewTooltip(profile.name)}
            onclick={() => {
              if (!applyDisabled) onApplyProfile(profile);
            }}
            class="studio-focus-ring studio-disabled-surface flex min-w-0 flex-1 items-center gap-1.5 rounded-l-full px-2.5 py-1.5 text-left text-[11px] font-medium"
          >
            <span
              class={`h-1.5 w-1.5 shrink-0 rounded-full ${
                active
                  ? 'bg-accent-cyan'
                  : exceedsBandLimit
                    ? 'bg-accent-amber'
                    : 'bg-studio-border'
              }`}
            ></span>
            <span class="truncate">{profile.name}</span>
          </button>
          <button
            type="button"
            data-testid="console-quick-peq-edit-btn"
            disabled={effectiveOtaLocked}
            aria-label={`${m.console.quickPeq.editInWorkbenchTooltip} ${profile.name}`}
            title={effectiveOtaLocked
              ? m.console.quickPeq.otaLockedTooltip
              : m.console.quickPeq.editInWorkbenchTooltip}
            onclick={() => {
              if (!effectiveOtaLocked) onEditInWorkbench(profile);
            }}
            class="studio-focus-ring studio-disabled-surface shrink-0 rounded-r-full px-2 py-1.5 text-studio-subtle transition-colors hover:text-accent-amber"
          >
            <SlidersHorizontal class="h-3 w-3" />
          </button>
        </div>
      {/each}
    </div>
    {#if !canWritePeqHardware}
      <p class="mt-1.5 text-[10.5px] leading-snug text-studio-subtle">
        {m.console.quickPeq.previewOnlyHint}
      </p>
    {/if}
  {/if}
</div>
