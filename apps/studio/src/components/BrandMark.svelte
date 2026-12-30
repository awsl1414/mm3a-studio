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
    rx="8.5"
    fill="var(--color-studio-panel)"
    stroke="var(--color-studio-border)"
    stroke-width="1.35"
  />
  <circle cx="18" cy="9.75" r="2.15" stroke="var(--color-studio-muted)" stroke-width="1.2" />
  <circle cx="24.2" cy="9.75" r="1.4" fill={ledHex} />
  <circle cx="18" cy="21.25" r="6.85" stroke="var(--color-studio-ink)" stroke-width="1.65" />
  <circle
    cx="18"
    cy="21.25"
    r="2.9"
    fill="var(--color-studio-elevated)"
    stroke="var(--color-accent-amber)"
    stroke-width="1.35"
  />
</svg>
