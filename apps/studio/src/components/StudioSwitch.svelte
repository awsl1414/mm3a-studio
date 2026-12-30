<script lang="ts">
import { Switch } from 'bits-ui';

interface Props {
  checked: boolean;
  disabled?: boolean;
  label: string;
  onChange: (checked: boolean) => void;
}

let { checked, disabled = false, label, onChange }: Props = $props();
</script>

<Switch.Root
  {checked}
  {disabled}
  aria-label={label}
  onCheckedChange={(value) => onChange(value)}
  class="peer inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border border-studio-border p-0.5 transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-cyan disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel data-[state=checked]:border-accent-amber/60 data-[state=checked]:bg-accent-amber data-[state=unchecked]:bg-studio-elevated disabled:data-[state=checked]:border-studio-border disabled:data-[state=checked]:bg-studio-elevated"
>
  <Switch.Thumb
    class={`pointer-events-none block h-3.5 w-3.5 rounded-full shadow-sm transition-transform data-[state=checked]:translate-x-4 data-[state=unchecked]:translate-x-0 ${
      disabled
        ? 'bg-studio-disabled'
        : 'data-[state=checked]:bg-studio-on-accent data-[state=unchecked]:bg-studio-ink'
    }`}
  />
</Switch.Root>
