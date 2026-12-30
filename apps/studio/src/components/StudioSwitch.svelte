<script lang="ts">
import { Switch } from 'bits-ui';
import { onDestroy } from 'svelte';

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

function triggerJellyStretch(): void {
  if (disabled) return;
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
  triggerJellyStretch();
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
  data-jelly={pressing || stretching ? '1' : '0'}
  onpointerdown={() => {
    if (!disabled) pressing = true;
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
  class="studio-jelly-switch peer inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-studio-border p-0.5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-cyan disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel data-[state=checked]:border-accent-amber/65 data-[state=checked]:bg-accent-amber data-[state=unchecked]:bg-studio-elevated disabled:data-[state=checked]:border-studio-border disabled:data-[state=checked]:bg-studio-elevated"
>
  <Switch.Thumb
    class={`studio-jelly-thumb pointer-events-none block h-3.5 w-3.5 rounded-full ${
      disabled
        ? 'bg-studio-disabled'
        : 'data-[state=checked]:bg-studio-on-accent data-[state=unchecked]:bg-studio-ink'
    }`}
  />
</Switch.Root>
