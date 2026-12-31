<script lang="ts">
interface Props {
  size?: number;
  ledHex?: string;
  className?: string;
}

let { size = 30, ledHex = '#38bdf8', className = '' }: Props = $props();

const uid = $props.id();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 36 36"
  fill="none"
  xmlns="http://www.w3.org/2000/svg"
  aria-hidden="true"
  class={['shrink-0', className]}
>
  <defs>
    <linearGradient id={`${uid}-cabinet`} x1="18" y1="2" x2="18" y2="34" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#1a2030" />
      <stop offset="100%" stop-color="#090c14" />
    </linearGradient>
    <linearGradient id={`${uid}-rim`} x1="18" y1="2" x2="18" y2="34" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#3b4969" />
      <stop offset="50%" stop-color="#222b42" />
      <stop offset="100%" stop-color="#141a28" />
    </linearGradient>
    <radialGradient id={`${uid}-cone`} cx="17.2" cy="18.6" r="6.5" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#1c2438" />
      <stop offset="65%" stop-color="#0d111d" />
      <stop offset="100%" stop-color="#05070d" />
    </radialGradient>
    <linearGradient id={`${uid}-titanium`} x1="14" y1="6.5" x2="22" y2="26.5" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#ffffff" />
      <stop offset="32%" stop-color="#dce4f2" />
      <stop offset="72%" stop-color="#9aa8c0" />
      <stop offset="100%" stop-color="#7c8aa6" />
    </linearGradient>
    <linearGradient id={`${uid}-coil`} x1="16" y1="16.5" x2="20" y2="22.8" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#fef3c7" />
      <stop offset="30%" stop-color="#f5c976" />
      <stop offset="70%" stop-color="#cf8631" />
      <stop offset="100%" stop-color="#a85c1b" />
    </linearGradient>
  </defs>
  <rect
    x="2"
    y="2"
    width="32"
    height="32"
    rx="8.5"
    fill={`url(#${uid}-cabinet)`}
    stroke={`url(#${uid}-rim)`}
    stroke-width="1.25"
  />
  <rect
    x="4"
    y="4"
    width="28"
    height="28"
    rx="6.6"
    stroke="#ffffff"
    stroke-opacity="0.08"
    stroke-width="0.65"
  />
  <circle cx="18" cy="9.1" r="2.9" fill="#05070d" fill-opacity="0.72" />
  <circle cx="18" cy="9.1" r="2.0" fill="#0b0f1a" stroke={`url(#${uid}-titanium)`} stroke-width="1.05" />
  <circle cx="17.5" cy="8.65" r="0.55" fill="#e2e8f0" fill-opacity="0.34" />
  <circle cx="18" cy="19.65" r="7.0" fill="#05070d" fill-opacity="0.78" />
  <circle
    cx="18"
    cy="19.65"
    r="6.1"
    fill={`url(#${uid}-cone)`}
    stroke={`url(#${uid}-titanium)`}
    stroke-width="1.35"
  />
  <circle cx="18" cy="19.65" r="4.65" stroke="#94a3b8" stroke-opacity="0.18" stroke-width="0.55" />
  <circle cx="18" cy="19.65" r="2.65" fill="#0c101b" stroke={`url(#${uid}-coil)`} stroke-width="1.1" />
  <circle cx="17.2" cy="18.9" r="0.6" fill="#e2e8f0" fill-opacity="0.30" />
  <rect
    x="13.8"
    y="28.35"
    width="8.4"
    height="2.25"
    rx="1.125"
    fill="#04060c"
    stroke="#94a3b8"
    stroke-opacity="0.16"
    stroke-width="0.45"
  />
  <rect x="14.55" y="28.75" width="6.9" height="1.45" rx="0.725" fill={ledHex} />
  <rect x="15.3" y="28.9" width="5.4" height="0.42" rx="0.21" fill="#ffffff" fill-opacity="0.48" />
</svg>
