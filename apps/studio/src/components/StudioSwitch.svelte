<script lang="ts">
import { Switch } from 'bits-ui';
import { onDestroy } from 'svelte';
import { motionStore } from '../lib/stores/motion.svelte';

interface Props {
  checked: boolean;
  disabled?: boolean;
  label: string;
  onChange: (checked: boolean) => void;
}

let { checked, disabled = false, label, onChange }: Props = $props();

let pressing = $state(false);
let stretching = $state(false);
let stretchTimer: ReturnType<typeof setTimeout> | null = null;

let motionSpec = $derived(motionStore.effectiveSpec);
let canElongate = $derived(!disabled && motionSpec.enableSwitchElongation);
let isInstant = $derived(motionSpec.indicatorStrategy === 'instant');

function triggerElongation(): void {
  if (!canElongate) return;
  stretching = true;
  if (stretchTimer !== null) {
    clearTimeout(stretchTimer);
  }
  stretchTimer = setTimeout(() => {
    stretching = false;
    stretchTimer = null;
  }, 190);
}

function handleCheckedChange(next: boolean): void {
  triggerElongation();
  onChange(next);
}

onDestroy(() => {
  if (stretchTimer !== null) {
    clearTimeout(stretchTimer);
    stretchTimer = null;
  }
});
</script>

<Switch.Root
  {checked}
  {disabled}
  aria-label={label}
  data-jelly="0"
  data-elongate={canElongate && (pressing || stretching) ? '1' : '0'}
  data-motion-style={motionSpec.id}
  data-instant={isInstant ? '1' : '0'}
  onpointerdown={() => {
    if (canElongate) pressing = true;
  }}
  onpointerup={() => {
    pressing = false;
  }}
  onpointercancel={() => {
    pressing = false;
  }}
  onpointerleave={() => {
    pressing = false;
  }}
  onCheckedChange={handleCheckedChange}
  class="studio-jelly-switch studio-switch-root peer inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-studio-border p-0.5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-cyan disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel data-[state=checked]:border-accent-amber/65 data-[state=checked]:bg-accent-amber data-[state=unchecked]:bg-studio-elevated disabled:data-[state=checked]:border-studio-border disabled:data-[state=checked]:bg-studio-elevated"
>
  <Switch.Thumb
    class={`studio-jelly-thumb studio-switch-knob pointer-events-none block h-3.5 w-3.5 rounded-full ${
      disabled
        ? 'bg-studio-disabled'
        : 'data-[state=checked]:bg-studio-on-accent data-[state=unchecked]:bg-studio-ink'
    }`}
  />
</Switch.Root>

<style>
  /* 按压延展弹簧旋钮：通过真实宽度延展约 21%（14px -> 17px）保持两端完美圆弧，不挤压畸变 */
  :global(.studio-switch-root .studio-switch-knob) {
    width: 14px;
    transition-property: transform, width, background-color, box-shadow;
    transition-duration: 210ms;
    transition-timing-function: var(--ease-spring-pop);
  }

  :global(.studio-switch-root[data-elongate='1']:not(:disabled) .studio-switch-knob) {
    width: 17px;
    transform: translate3d(0, 0, 0);
  }

  :global(
      .studio-switch-root[data-elongate='1']:not(:disabled) .studio-switch-knob[data-state='checked']
    ) {
    width: 17px;
    transform: translate3d(13px, 0, 0);
  }

  :global(.studio-switch-root[data-instant='1']),
  :global(.studio-switch-root[data-instant='1'] .studio-switch-knob) {
    transition-duration: 0.01ms;
  }
</style>
