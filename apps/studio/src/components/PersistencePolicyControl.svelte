<script lang="ts">
import { deviceStore } from '../lib/stores';
import {
  displayPersistencePolicyForTrack,
  type SwitchControlId,
  type SwitchPersistenceMode,
} from '../lib/switch-policy';
import { useViewI18n } from '../lib/view-active-context';
import { LiquidGlassSegment } from './ui';

interface Props {
  switchId: SwitchControlId;
  disabled?: boolean;
  onModeChange?: (mode: SwitchPersistenceMode) => void;
}

let { switchId, disabled = false, onModeChange }: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let policyEntry = $derived(
  displayPersistencePolicyForTrack(switchId, deviceStore.snapshot.firmwareTrack, {
    pureBle: deviceStore.isPureBleConnection,
  }),
);
let activeMode = $derived(deviceStore.getSwitchPersistenceMode(switchId));
let modeItems = $derived([
  { id: 'temporary' as const, title: m.common.persistence.temporaryTooltip },
  { id: 'persistent' as const, title: m.common.persistence.persistentTooltip },
]);

function selectMode(mode: SwitchPersistenceMode): void {
  if (disabled) return;
  if (deviceStore.setSwitchPersistenceMode(switchId, mode)) {
    onModeChange?.(mode);
  }
}
</script>

{#if policyEntry.policy === 'dual_mode'}
  <LiquidGlassSegment
    items={modeItems}
    value={activeMode}
    layout="fit"
    role="radiogroup"
    ariaLabel={m.common.persistence.dualModeGroupAriaLabel}
    slotName={`persistence-${switchId}`}
    accent={activeMode === 'persistent' ? 'amber' : 'cyan'}
    {disabled}
    trackClass="shrink-0 rounded-full p-0.5 text-[10px] [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
    itemClass={isMobileFormFactor
      ? 'studio-mobile-hit-slop flex min-h-[32px] items-center justify-center rounded-full px-2.5 py-1 font-medium'
      : 'flex items-center justify-center rounded-full px-2 py-0.5 font-medium'}
    onChange={selectMode}
  >
    {#snippet item({ item: entry, active })}
      <span
        class={disabled
          ? 'text-studio-disabled'
          : active
            ? entry.id === 'persistent'
              ? 'text-accent-amber'
              : 'text-accent-cyan'
            : 'text-studio-subtle'}
      >
        {entry.id === 'temporary'
          ? m.common.persistence.temporaryLabel
          : m.common.persistence.persistentLabel}
      </span>
    {/snippet}
  </LiquidGlassSegment>
{:else if policyEntry.policy === 'temporary_only'}
  <span
    title={policyEntry.displayBadge === 'session_only'
      ? m.common.persistence.sessionOnlyTooltip
      : m.common.persistence.temporaryOnlyTooltip}
    class="inline-flex shrink-0 items-center rounded-full border border-accent-cyan/35 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan"
  >
    {policyEntry.displayBadge === 'session_only'
      ? m.common.persistence.sessionOnlyBadge
      : m.common.persistence.temporaryOnlyBadge}
  </span>
{:else}
  <span
    title={m.common.persistence.persistentOnlyTooltip}
    class="inline-flex shrink-0 items-center rounded-full border border-accent-emerald/35 bg-accent-emerald/10 px-2 py-0.5 text-[10px] font-medium text-accent-emerald"
  >
    {m.common.persistence.persistentOnlyBadge}
  </span>
{/if}
