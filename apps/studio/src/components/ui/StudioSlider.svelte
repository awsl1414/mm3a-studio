<script lang="ts">
interface Props {
  value: number;
  min: number;
  max: number;
  step?: number;
  disabled?: boolean;
  ariaLabel: string;
  accentColor?: string;
  bipolarCenter?: number | null;
  class?: string;
  oninput?: (value: number, event: Event) => void;
  onchange?: (value: number, event: Event) => void;
  onpointerdown?: (event: PointerEvent) => void;
  onpointerup?: (event: PointerEvent) => void;
  onpointercancel?: (event: PointerEvent) => void;
  onlostpointercapture?: (event: PointerEvent) => void;
  onblur?: (event: FocusEvent) => void;
}

let {
  value,
  min,
  max,
  step = 1,
  disabled = false,
  ariaLabel,
  accentColor = 'var(--color-accent-amber)',
  bipolarCenter = null,
  class: className = '',
  oninput,
  onchange,
  onpointerdown,
  onpointerup,
  onpointercancel,
  onlostpointercapture,
  onblur,
}: Props = $props();

let dragging = $state(false);

let clampedRatio = $derived.by(() => {
  const span = max - min;
  if (span <= 0) return 0;
  return Math.max(0, Math.min(1, (value - min) / span));
});

let pct = $derived(clampedRatio * 100);

let centerPct = $derived.by(() => {
  if (bipolarCenter === null) return null;
  const span = max - min;
  if (span <= 0) return 50;
  return Math.max(0, Math.min(100, ((bipolarCenter - min) / span) * 100));
});

let fillBackground = $derived.by(() => {
  const track = 'var(--color-studio-elevated)';
  const fillColor = disabled
    ? 'color-mix(in oklab, var(--color-studio-disabled) 55%, var(--color-studio-elevated))'
    : accentColor;
  if (centerPct !== null) {
    const start = Math.min(centerPct, pct).toFixed(2);
    const end = Math.max(centerPct, pct).toFixed(2);
    return `linear-gradient(to right, ${track} 0%, ${track} ${start}%, ${fillColor} ${start}%, ${fillColor} ${end}%, ${track} ${end}%, ${track} 100%)`;
  }
  const stop = pct.toFixed(2);
  return `linear-gradient(to right, ${fillColor} 0%, ${fillColor} ${stop}%, ${track} ${stop}%, ${track} 100%)`;
});

let inlineStyle = $derived(
  `--slider-accent:${disabled ? 'var(--color-studio-disabled)' : accentColor}; --slider-fill-bg:${fillBackground};`,
);

function handlePointerDown(event: PointerEvent): void {
  dragging = true;
  onpointerdown?.(event);
}

function handlePointerUp(event: PointerEvent): void {
  dragging = false;
  onpointerup?.(event);
}

function handlePointerCancel(event: PointerEvent): void {
  dragging = false;
  onpointercancel?.(event);
}

function handleLostPointerCapture(event: PointerEvent): void {
  const wasDragging = dragging;
  dragging = false;
  onlostpointercapture?.(event);
  if (wasDragging) {
    onpointercancel?.(event);
  }
}

function handleBlur(event: FocusEvent): void {
  dragging = false;
  onblur?.(event);
}

function handleInput(event: Event): void {
  const next = Number((event.currentTarget as HTMLInputElement).value);
  oninput?.(next, event);
}

function handleChange(event: Event): void {
  const next = Number((event.currentTarget as HTMLInputElement).value);
  onchange?.(next, event);
}
</script>

<div
  data-ui-primitive="studio-slider"
  data-dragging={dragging ? 'true' : 'false'}
  class={`relative isolate flex w-full items-center py-1 ${className}`.trim()}
>
  {#if centerPct !== null}
    <span
      aria-hidden="true"
      class="pointer-events-none absolute top-1/2 h-3 w-0.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-studio-muted/55"
      style={`left:${centerPct.toFixed(2)}%;`}
    ></span>
  {/if}
  <input
    type="range"
    {min}
    {max}
    {step}
    {disabled}
    {value}
    aria-label={ariaLabel}
    style={inlineStyle}
    onpointerdown={handlePointerDown}
    onpointerup={handlePointerUp}
    onpointercancel={handlePointerCancel}
    onlostpointercapture={handleLostPointerCapture}
    onblur={handleBlur}
    oninput={handleInput}
    onchange={handleChange}
    class="studio-fader relative z-10 w-full"
  />
</div>
