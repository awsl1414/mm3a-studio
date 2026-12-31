<script lang="ts">
import { onMount, untrack } from 'svelte';
import type { MascotExpression, MascotPersonaId, StudioThemeId } from '../../lib/types';
import { useViewActive } from '../../lib/view-active-context';
import {
  ANIME_PERSONA_PALETTES,
  clampGazeOffset,
  type MascotPose,
  THEME_AURA_PALETTES,
} from './mascot-art-palettes';
import { resolvePersonaPortraitSprite } from './persona-sprites';

interface Props {
  persona: MascotPersonaId;
  expression: MascotExpression;
  pose: MascotPose;
  theme: StudioThemeId;
  ledColorHex: string;
  vuLevel: number;
  audioReactive: boolean;
  tapped: boolean;
  hovered?: boolean;
  gazeX: number;
  gazeY: number;
  reducedMotion: boolean;
  ariaLabel: string;
}

let {
  persona,
  expression,
  pose,
  theme,
  ledColorHex,
  vuLevel,
  audioReactive,
  tapped,
  hovered = false,
  gazeX,
  gazeY,
  reducedMotion,
  ariaLabel,
}: Props = $props();

const HALO_CANVAS_SIZE = 96;
const isViewActive = useViewActive();
let viewActive = $derived(isViewActive());
let documentHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
let haloCanvasEl = $state<HTMLCanvasElement | null>(null);
let haloCtx: CanvasRenderingContext2D | null = null;
let haloRafId: number | null = null;
let lastHaloKey = '';
let cachedHaloStampColor = '';
let cachedHaloStamp: HTMLCanvasElement | null = null;

let p = $derived(ANIME_PERSONA_PALETTES[persona]);
let aura = $derived(THEME_AURA_PALETTES[theme]);
let clampedVu = $derived(audioReactive ? Math.max(0, Math.min(1, vuLevel)) : 0);
let activeLed = $derived(ledColorHex || p.defaultLedHex);
let gx = $derived(clampGazeOffset(gazeX, 2.0));
let gy = $derived(clampGazeOffset(gazeY, 1.4));

let isHappy = $derived(pose === 'happy_tap' || tapped);
let isSleep = $derived(pose === 'sit_sleep');
// 律动动画仅在真实音频播放（VU > 阈值）时激活，静默空转期保持零无限 CSS 动画。
let isGroove = $derived(
  clampedVu > 0.05 && (pose === 'listen_groove' || expression === 'listening'),
);
let isOverdrive = $derived(aura.isOverdrive || expression === 'secret_overdrive');
let interactiveMotionAllowed = $derived(viewActive && !documentHidden && !reducedMotion);
let isGrooveAnimating = $derived(interactiveMotionAllowed && isGroove);
let isBreatheAnimating = $derived(interactiveMotionAllowed && !isGroove && (hovered || tapped));
let isSparkleAnimating = $derived(interactiveMotionAllowed && (isGroove || hovered || tapped));
let portraitSrc = $derived(resolvePersonaPortraitSprite(persona, pose, expression, tapped));
let spriteParallaxTransform = $derived(
  reducedMotion
    ? 'translate3d(0, 0, 0)'
    : `translate3d(${(gx * 0.7).toFixed(2)}px, ${(gy * 0.55).toFixed(2)}px, 0)`,
);

// 静态渐变样式严格与 20Hz VU 解耦，避免每帧重建 radial-gradient 字符串与 DOM style 属性变更。
let shellStyle = $derived(
  `background: radial-gradient(circle at 50% 34%, ${aura.backdropFrom}, ${aura.backdropTo} 72%, transparent 100%); box-shadow: inset 0 0 0 1px ${isOverdrive ? aura.ringSecondary : activeLed}4d, 0 4px 14px -6px ${activeLed}36;`,
);
let ambientGlowStyle = $derived(
  `background: radial-gradient(circle at 50% 42%, ${activeLed}44 0%, ${aura.ringPrimary}1c 46%, transparent 74%);`,
);

function getHaloStamp(colorHex: string): HTMLCanvasElement | null {
  if (typeof document === 'undefined') return null;
  if (cachedHaloStamp && cachedHaloStampColor === colorHex) {
    return cachedHaloStamp;
  }
  const stamp = document.createElement('canvas');
  stamp.width = HALO_CANVAS_SIZE;
  stamp.height = HALO_CANVAS_SIZE;
  const sctx = stamp.getContext('2d');
  if (!sctx) return null;
  const half = HALO_CANVAS_SIZE * 0.5;
  const grad = sctx.createRadialGradient(half, half * 0.96, 0, half, half * 0.96, half * 0.88);
  grad.addColorStop(0, `${colorHex}52`);
  grad.addColorStop(0.56, `${colorHex}1c`);
  grad.addColorStop(1, 'rgba(0, 0, 0, 0)');
  sctx.fillStyle = grad;
  sctx.fillRect(0, 0, HALO_CANVAS_SIZE, HALO_CANVAS_SIZE);
  cachedHaloStamp = stamp;
  cachedHaloStampColor = colorHex;
  return stamp;
}

function paintVuHalo(): void {
  haloRafId = null;
  if (!haloCanvasEl || !viewActive || documentHidden) return;
  const ctx = haloCtx ?? haloCanvasEl.getContext('2d');
  if (!ctx) return;
  haloCtx = ctx;
  const alpha = Number((0.18 + clampedVu * 0.72).toFixed(3));
  const key = `${activeLed}|${alpha}`;
  if (key === lastHaloKey) return;
  lastHaloKey = key;

  if (haloCanvasEl.width !== HALO_CANVAS_SIZE) haloCanvasEl.width = HALO_CANVAS_SIZE;
  if (haloCanvasEl.height !== HALO_CANVAS_SIZE) haloCanvasEl.height = HALO_CANVAS_SIZE;

  ctx.clearRect(0, 0, HALO_CANVAS_SIZE, HALO_CANVAS_SIZE);
  const stamp = getHaloStamp(activeLed);
  if (!stamp) return;
  ctx.save();
  ctx.globalAlpha = alpha;
  ctx.drawImage(stamp, 0, 0);
  ctx.restore();
}

function scheduleVuHaloPaint(): void {
  if (!haloCanvasEl || !viewActive || documentHidden) return;
  if (typeof requestAnimationFrame !== 'function') {
    paintVuHalo();
    return;
  }
  if (haloRafId !== null) return;
  haloRafId = requestAnimationFrame(paintVuHalo);
}

$effect(() => {
  void clampedVu;
  void activeLed;
  const active = viewActive;
  const hidden = documentHidden;
  if (!active || hidden) {
    if (haloRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(haloRafId);
      haloRafId = null;
    }
    return;
  }
  untrack(() => scheduleVuHaloPaint());
});

onMount(() => {
  documentHidden = typeof document !== 'undefined' ? document.hidden : false;
  const handleVisibility = () => {
    documentHidden = document.hidden;
  };
  document.addEventListener('visibilitychange', handleVisibility);
  scheduleVuHaloPaint();
  return () => {
    if (haloRafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(haloRafId);
      haloRafId = null;
    }
    haloCtx = null;
    cachedHaloStamp = null;
    cachedHaloStampColor = '';
    document.removeEventListener('visibilitychange', handleVisibility);
  };
});
</script>

<!-- 统一旗舰日系赛璐璐透明 WebP 侧栏半身立绘（2.5D 呼吸 + Canvas2D 零 DOM 变更 VU 光晕 + GPU 合成星芒层） -->
<div
  class="mascot-portrait-shell relative h-full w-full overflow-hidden rounded-[var(--studio-radius-inner)] select-none"
  style={shellStyle}
  data-mascot-renderer="webp"
  data-mascot-persona={persona}
  data-interactive-motion={interactiveMotionAllowed ? '1' : '0'}
>
  <!-- 静态基础耳机光环晕染（严格绑定输入源 LED 色值与主题，20Hz VU 期间零 style 变更） -->
  <div
    aria-hidden="true"
    class="pointer-events-none absolute inset-0 opacity-60"
    style={ambientGlowStyle}
  ></div>

  <!-- 静态声学星轨细弧（零 20Hz SVG stroke-opacity 属性变更） -->
  <svg
    viewBox="0 0 180 180"
    class="pointer-events-none absolute inset-0 h-full w-full"
    aria-hidden="true"
  >
    <circle
      cx="90"
      cy="86"
      r="68"
      fill="none"
      stroke={isOverdrive ? aura.ringSecondary : activeLed}
      stroke-opacity={isOverdrive ? '0.45' : '0.26'}
      stroke-width={isOverdrive ? '1.2' : '0.85'}
      stroke-dasharray="5 4"
    />
    <path
      d="M14 142 Q54 124 90 134 T166 126"
      fill="none"
      stroke={activeLed}
      stroke-opacity="0.32"
      stroke-width="1.1"
    />
  </svg>

  <!-- 2.5D 轻呼吸 / 听歌律动 / 轻触弹跳立绘精灵层（独立 Canvas2D 光晕层，20Hz VU 期间 0 DOM 变更） -->
  <div
    class={[
      'mascot-portrait-stage relative z-10 h-full w-full',
      isGrooveAnimating && 'portrait-groove',
      isBreatheAnimating && 'portrait-breathe',
      interactiveMotionAllowed && tapped && 'portrait-pop',
    ]}
  >
    <canvas
      bind:this={haloCanvasEl}
      aria-hidden="true"
      data-testid="mascot-portrait-vu-halo"
      class="mascot-vu-halo-canvas pointer-events-none absolute inset-2 h-[calc(100%-1rem)] w-[calc(100%-1rem)] rounded-full"
    ></canvas>
    <img
      src={portraitSrc}
      alt={ariaLabel}
      draggable="false"
      decoding="async"
      class="pointer-events-none relative z-10 h-full w-full object-contain object-bottom will-change-transform"
      style={`transform: ${spriteParallaxTransform} scale(1.06); filter: drop-shadow(0 3px 8px rgba(8, 13, 28, 0.32));`}
    />
  </div>

  <!-- 极细顶部玻璃高光边 -->
  <div
    aria-hidden="true"
    class="pointer-events-none absolute inset-0 z-20 rounded-[inherit]"
    style="box-shadow: inset 0 1px 0 0 rgba(255, 255, 255, 0.26);"
  ></div>

  <!-- 静态情境装饰（零内部 SVG <g>/<polygon> transform 动画） -->
  {#if isHappy || isGroove || isOverdrive || isSleep}
    <svg
      viewBox="0 0 180 180"
      class="pointer-events-none absolute inset-0 z-20 h-full w-full"
      aria-hidden="true"
    >
      {#if isHappy}
        <path
          d="M148 28 C148 25 152 24 154 27 C156 24 160 25 160 28 C160 32 154 36 154 36 C154 36 148 32 148 28 Z"
          fill={p.blush}
          opacity="0.92"
        />
      {:else if isGroove || isOverdrive}
        <polygon
          points="26,30 27.6,34 31.6,35.6 27.6,37.2 26,41.2 24.4,37.2 20.4,35.6 24.4,34"
          fill={aura.sparkle}
          opacity="0.82"
        />
      {:else if isSleep}
        <path
          d="M146 24 A7.5 7.5 0 1 0 156 34 A5.6 5.6 0 1 1 146 24 Z"
          fill={p.broochGlow}
          opacity="0.9"
        />
      {/if}
    </svg>
  {/if}

  <!-- 独立 HTML 合成器层承载微星光 / 律动音符脉冲，杜绝 Blink 60Hz 内部 SVG <g> Layout 重排 -->
  {#if isHappy}
    <div
      aria-hidden="true"
      class={[
        'mascot-sparkle-layer pointer-events-none absolute top-[14%] left-[10%] z-20 h-[11%] w-[11%]',
        isSparkleAnimating && 'mascot-sparkle-twinkle',
      ]}
    >
      <svg viewBox="0 0 20 20" class="h-full w-full">
        <polygon
          points="10,1 12.2,7.2 18.5,9.5 12.2,11.8 10,18 7.8,11.8 1.5,9.5 7.8,7.2"
          fill={aura.sparkle}
        />
      </svg>
    </div>
  {:else if isGroove || isOverdrive}
    <div
      aria-hidden="true"
      class={[
        'mascot-sparkle-layer pointer-events-none absolute top-[10%] right-[6%] z-20 h-[16%] w-[16%]',
        isSparkleAnimating && 'mascot-sparkle-twinkle',
      ]}
    >
      <svg viewBox="0 0 28 28" class="h-full w-full" fill={activeLed} opacity="0.92">
        <path
          d="M9 22 V6 L21 3 V17"
          fill="none"
          stroke={activeLed}
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
        />
        <ellipse cx="6.5" cy="22.5" rx="3.4" ry="2.4" />
        <ellipse cx="18.5" cy="17.5" rx="3.4" ry="2.4" />
      </svg>
    </div>
  {/if}
</div>

<style>
  .mascot-vu-halo-canvas {
    contain: strict;
  }

  .mascot-portrait-stage {
    transform-origin: 50% 94%;
  }

  .mascot-sparkle-layer {
    contain: layout style paint;
    transform-origin: center;
    will-change: transform, opacity;
  }

  .mascot-sparkle-twinkle {
    animation: mascot-sparkle-pulse 2.2s ease-in-out infinite;
  }

  .portrait-breathe {
    animation: mascot-portrait-breathe 3.6s ease-in-out infinite;
  }

  .portrait-groove {
    animation: mascot-portrait-groove 0.9s ease-in-out infinite;
  }

  .portrait-pop {
    animation: mascot-portrait-pop 0.36s cubic-bezier(0.22, 1.35, 0.36, 1);
  }

  @media (hover: hover) and (pointer: fine) {
    .mascot-portrait-shell[data-interactive-motion='1']:hover
      .mascot-portrait-stage:not(.portrait-groove) {
      animation: mascot-portrait-breathe 3.6s ease-in-out infinite;
    }

    .mascot-portrait-shell[data-interactive-motion='1']:hover .mascot-sparkle-layer {
      animation: mascot-sparkle-pulse 2.2s ease-in-out infinite;
    }
  }

  @keyframes mascot-portrait-breathe {
    0%,
    100% {
      transform: translateY(0px) scaleY(1);
    }
    50% {
      transform: translateY(-1.5px) scaleY(1.008);
    }
  }

  @keyframes mascot-portrait-groove {
    0%,
    100% {
      transform: translateY(0px) rotate(-1.2deg);
    }
    50% {
      transform: translateY(-2.4px) rotate(1.4deg);
    }
  }

  @keyframes mascot-portrait-pop {
    0% {
      transform: scale(1);
    }
    40% {
      transform: scale(1.045) translateY(-2.5px);
    }
    100% {
      transform: scale(1);
    }
  }

  @keyframes mascot-sparkle-pulse {
    0%,
    100% {
      opacity: 0.55;
      transform: scale(0.92);
    }
    50% {
      opacity: 1;
      transform: scale(1.08);
    }
  }

  :global(:root[data-motion-style='minimal']) .mascot-sparkle-twinkle,
  :global(:root[data-motion-style='minimal']) .portrait-breathe,
  :global(:root[data-motion-style='minimal']) .portrait-groove,
  :global(:root[data-motion-style='minimal']) .portrait-pop,
  :global(:root[data-motion-style='minimal']) .mascot-portrait-shell:hover .mascot-portrait-stage,
  :global(:root[data-motion-style='minimal']) .mascot-portrait-shell:hover .mascot-sparkle-layer {
    animation: none;
  }
</style>
