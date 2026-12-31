<script lang="ts">
import { DEFAULT_THEME_ID } from '../../lib/constants';
import type { MascotExpression, MascotPersonaId, StudioThemeId } from '../../lib/types';
import MascotPetArt from './MascotPetArt.svelte';
import MascotPortraitArt from './MascotPortraitArt.svelte';
import {
  ANIME_PERSONA_PALETTES,
  type MascotFacing,
  type MascotPose,
  type MascotVariant,
  resolvePoseFromExpression,
  THEME_AURA_PALETTES,
} from './mascot-art-palettes';

interface Props {
  persona: MascotPersonaId;
  expression: MascotExpression;
  variant?: MascotVariant;
  pose?: MascotPose;
  facing?: MascotFacing;
  theme?: StudioThemeId;
  ledColorHex?: string;
  customAvatar?: string | null;
  vuLevel?: number;
  audioReactive?: boolean;
  tapped?: boolean;
  hovered?: boolean;
  gazeX?: number;
  gazeY?: number;
  dragTiltDeg?: number;
  reducedMotion?: boolean;
  paused?: boolean;
  isNightSleep?: boolean;
  ariaLabel?: string;
  class?: string;
}

let {
  persona,
  expression,
  variant = 'portrait',
  pose,
  facing = 'right',
  theme = DEFAULT_THEME_ID,
  ledColorHex,
  customAvatar = null,
  vuLevel = 0,
  audioReactive = true,
  tapped = false,
  hovered = false,
  gazeX = 0,
  gazeY = 0,
  dragTiltDeg = 0,
  reducedMotion = false,
  paused = false,
  isNightSleep = false,
  ariaLabel = 'Acoustic Mascot',
  class: className = 'h-full w-full',
}: Props = $props();

let palette = $derived(ANIME_PERSONA_PALETTES[persona]);
let aura = $derived(THEME_AURA_PALETTES[theme]);
let effectivePose = $derived<MascotPose>(pose ?? resolvePoseFromExpression(expression));
let effectiveLed = $derived(ledColorHex ?? palette.defaultLedHex);
let clampedVu = $derived(audioReactive ? Math.max(0, Math.min(1, vuLevel)) : 0);
</script>

{#if customAvatar}
  <!-- 用户自定义本地立绘槽位：柔和浮雕视窗 + 实时输入源 LED 光环，无损兼容 portrait 与 pet 双形态 -->
  <div
    class={`relative flex items-center justify-center overflow-hidden ${
      variant === 'pet'
        ? 'rounded-[var(--studio-radius-card)] border bg-studio-surface/70 p-1.5 shadow-lg backdrop-blur-md'
        : 'rounded-[var(--studio-radius-inner)] border bg-studio-panel/60 p-0.5'
    } ${className}`}
    style={`border-color:${effectiveLed}66; box-shadow: 0 0 ${Math.round(8 + clampedVu * 14)}px ${effectiveLed}33;`}
  >
    <img
      src={customAvatar}
      alt={ariaLabel}
      class={`h-full w-full object-cover ${
        variant === 'pet'
          ? 'rounded-[var(--studio-radius-inner)]'
          : 'rounded-[var(--studio-radius-control)]'
      }`}
      style={variant === 'pet' && facing === 'left' ? 'transform: scaleX(-1);' : undefined}
    />
    <span
      class="pointer-events-none absolute inset-0 rounded-[inherit]"
      style={`box-shadow: inset 0 0 0 1.5px ${aura.ringPrimary}40;`}
    ></span>
  </div>
{:else if variant === 'pet'}
  <div class={`relative select-none ${className}`} data-mascot-variant="pet" data-mascot-pose={effectivePose}>
    <MascotPetArt
      {persona}
      {expression}
      pose={effectivePose}
      {facing}
      {theme}
      ledColorHex={effectiveLed}
      vuLevel={clampedVu}
      {audioReactive}
      {tapped}
      {gazeX}
      {gazeY}
      {dragTiltDeg}
      {reducedMotion}
      {paused}
      {isNightSleep}
      {ariaLabel}
    />
  </div>
{:else}
  <div
    class={`relative select-none ${className}`}
    data-mascot-variant="portrait"
    data-mascot-pose={effectivePose}
  >
    <MascotPortraitArt
      {persona}
      {expression}
      pose={effectivePose}
      {theme}
      ledColorHex={effectiveLed}
      vuLevel={clampedVu}
      {audioReactive}
      {tapped}
      {hovered}
      {gazeX}
      {gazeY}
      {reducedMotion}
      {ariaLabel}
    />
  </div>
{/if}
