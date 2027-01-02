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

function resetPressState(): void {
  pressing = false;
  stretching = false;
  if (stretchTimer !== null) {
    clearTimeout(stretchTimer);
    stretchTimer = null;
  }
}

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
  resetPressState();
});
</script>

<svelte:window onblur={resetPressState} />
<svelte:document
  onvisibilitychange={() => {
    if (document.hidden) resetPressState();
  }}
/>

<Switch.Root
  {checked}
  {disabled}
  aria-label={label}
  data-jelly="0"
  data-elongate={canElongate && (pressing || stretching) ? '1' : '0'}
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
  class="studio-jelly-switch studio-switch-root studio-mobile-hit-slop-icon peer isolate inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-studio-border p-0.5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-cyan disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel data-[state=checked]:border-accent-amber/65 data-[state=checked]:bg-accent-amber data-[state=unchecked]:border-studio-border data-[state=unchecked]:bg-studio-border/55 disabled:data-[state=checked]:border-studio-border disabled:data-[state=checked]:bg-studio-elevated"
>
  <Switch.Thumb
    class={`studio-jelly-thumb studio-switch-knob pointer-events-none block h-3.5 w-3.5 rounded-full ${
      disabled
        ? 'studio-switch-knob-disabled'
        : 'data-[state=checked]:bg-studio-on-accent data-[state=unchecked]:bg-white data-[state=unchecked]:shadow-xs data-[state=unchecked]:ring-1 data-[state=unchecked]:ring-black/10'
    }`}
  />
</Switch.Root>

<style>
  /* 纯 GPU 合成器旋钮延展（scaleX 替代 width 过渡，切换过程零布局重排） */
  :global(.studio-switch-root .studio-switch-knob) {
    transform-origin: 0% 50%;
    transition-property: transform, background-color, box-shadow;
    transition-duration: 210ms;
    transition-timing-function: var(--ease-spring-pop);
  }

  :global(.studio-switch-root .studio-switch-knob[data-state='checked']) {
    transform-origin: 100% 50%;
    transform: translate3d(16px, 0, 0) scaleX(1);
  }

  :global(.studio-switch-root[data-elongate='1']:not(:disabled) .studio-switch-knob) {
    transform: translate3d(0, 0, 0) scaleX(1.2143);
  }

  :global(
      .studio-switch-root[data-elongate='1']:not(:disabled) .studio-switch-knob[data-state='checked']
    ) {
    transform: translate3d(16px, 0, 0) scaleX(1.2143);
  }

  /* 亮色禁用态使用柔化白圆钮与细边，避开 app.css 的禁用 box-shadow 清零并防止深灰点过重 */
  :global(:root[data-scheme='light'] .studio-jelly-switch:disabled .studio-switch-knob-disabled),
  :global(:root:not([data-scheme]) .studio-jelly-switch:disabled .studio-switch-knob-disabled) {
    background-color: color-mix(in oklab, #ffffff 88%, transparent);
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.1);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme]) .studio-jelly-switch:disabled .studio-switch-knob-disabled) {
      background-color: var(--color-studio-disabled);
      box-shadow: none;
    }
  }

  :global(:root[data-scheme='dark'] .studio-jelly-switch:disabled .studio-switch-knob-disabled) {
    background-color: var(--color-studio-disabled);
  }

  :global(:root[data-motion-style='minimal'] .studio-switch-root),
  :global(:root[data-motion-style='minimal'] .studio-switch-root .studio-switch-knob) {
    transition-duration: 0.01ms;
  }
</style>
