<script lang="ts">
interface Props {
  size?: number;
  ledHex?: string;
}

let { size = 28, ledHex = 'var(--color-accent-amber)' }: Props = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 36 36"
  fill="none"
  xmlns="http://www.w3.org/2000/svg"
  aria-hidden="true"
>
  <rect
    x="2"
    y="2"
    width="32"
    height="32"
    rx="9"
    fill="var(--color-studio-panel)"
    stroke="var(--color-studio-border)"
    stroke-width="1.5"
  />
  <circle cx="18" cy="21" r="7.5" stroke="var(--color-studio-ink)" stroke-width="1.6" />
  <circle
    cx="18"
    cy="21"
    r="3"
    fill="var(--color-studio-elevated)"
    stroke="var(--color-accent-amber)"
    stroke-width="1.3"
  />
  <circle cx="18" cy="9.5" r="2.6" stroke="var(--color-studio-muted)" stroke-width="1.4" />
  <circle cx="27.5" cy="8.5" r="2.2" fill={ledHex} />
</svg>
