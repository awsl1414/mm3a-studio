<script lang="ts">
import type { MascotExpression, MascotPersonaId, StudioThemeId } from '../../lib/types';
import {
  ANIME_PERSONA_PALETTES,
  type MascotFacing,
  type MascotPose,
  THEME_AURA_PALETTES,
} from './mascot-art-palettes';
import {
  getCachedPersonaPetSprites,
  loadPersonaPetSprites,
  type PersonaPetSpritePack,
} from './persona-sprites';

interface Props {
  persona: MascotPersonaId;
  expression: MascotExpression;
  pose: MascotPose;
  facing: MascotFacing;
  theme: StudioThemeId;
  ledColorHex: string;
  vuLevel: number;
  audioReactive: boolean;
  tapped: boolean;
  gazeX: number;
  gazeY: number;
  dragTiltDeg: number;
  reducedMotion: boolean;
  paused?: boolean;
  isNightSleep?: boolean;
  ariaLabel: string;
}

let {
  persona,
  expression,
  pose,
  facing,
  theme,
  ledColorHex,
  vuLevel,
  audioReactive,
  tapped,
  dragTiltDeg,
  reducedMotion,
  paused = false,
  isNightSleep = false,
  ariaLabel,
}: Props = $props();

let p = $derived(ANIME_PERSONA_PALETTES[persona]);
let aura = $derived(THEME_AURA_PALETTES[theme]);
let clampedVu = $derived(audioReactive ? Math.max(0, Math.min(1, vuLevel)) : 0);
let activeLed = $derived(ledColorHex || p.defaultLedHex);
let motionDisabled = $derived(reducedMotion || paused);
let clampedTilt = $derived(
  motionDisabled ? 0 : Math.max(-10, Math.min(10, Number.isFinite(dragTiltDeg) ? dragTiltDeg : 0)),
);

let isWalk = $derived(pose === 'walk');
let isGroove = $derived(pose === 'listen_groove');
let isDockTop = $derived(pose === 'dock_top');
let isDockSide = $derived(pose === 'dock_side');
let isDrag = $derived(pose === 'drag_dangle');
let isHappy = $derived(pose === 'happy_tap' || tapped);
let isShush = $derived(pose === 'mute_shush');
let isGuard = $derived(pose === 'guard_focus');
let isSitSleep = $derived(pose === 'sit_sleep');
let isWave = $derived(pose === 'wave_bye');
let isOverdrive = $derived(aura.isOverdrive || expression === 'secret_overdrive');

let flipScaleX = $derived(facing === 'left' ? -1 : 1);

let asyncLoadedPacks = $state.raw<Partial<Record<MascotPersonaId, PersonaPetSpritePack>>>({});
let activePack = $derived(getCachedPersonaPetSprites(persona) ?? asyncLoadedPacks[persona] ?? null);
let petSpriteSrc = $derived(activePack?.sprites[pose] ?? null);

$effect(() => {
  const targetPersona = persona;
  if (getCachedPersonaPetSprites(targetPersona) || asyncLoadedPacks[targetPersona]) return;
  let cancelled = false;
  void loadPersonaPetSprites(targetPersona).then((pack) => {
    if (cancelled) return;
    asyncLoadedPacks = { ...asyncLoadedPacks, [targetPersona]: pack };
  });
  return () => {
    cancelled = true;
  };
});

let justLanded = $state(false);
let prevWasDrag = false;
let landTimer: ReturnType<typeof setTimeout> | null = null;

$effect(() => {
  const draggingNow = isDrag;
  if (prevWasDrag && !draggingNow && !motionDisabled) {
    justLanded = true;
    if (landTimer) clearTimeout(landTimer);
    landTimer = setTimeout(() => {
      justLanded = false;
      landTimer = null;
    }, 340);
  }
  prevWasDrag = draggingNow;
  return () => {
    if (landTimer) {
      clearTimeout(landTimer);
      landTimer = null;
    }
  };
});

let spriteStageStyle = $derived(
  `transform: rotate(${clampedTilt.toFixed(2)}deg) scaleX(${flipScaleX});`,
);
</script>

<!-- 统一旗舰商业级日系赛璐璐 11 姿态透明 WebP 桌面桌宠（2.5D 呼吸 + 惯性摆角 + 落地果冻回弹 + 实时 LED 音频光环） -->
<div
  class="relative flex h-full w-full items-end justify-center overflow-visible select-none"
  data-mascot-renderer="webp"
  data-mascot-persona={persona}
  data-mascot-pose={pose}
>
  <!-- 脚底柔光投影与音频电平脉动光环（贴边探头时隐藏，拎起时仅走合成层 transform/opacity 收缩） -->
  {#if !isDockTop && !isDockSide}
    <div
      aria-hidden="true"
      class={[
        'pointer-events-none absolute inset-x-[12%] bottom-1 h-4 origin-center rounded-full transition-[transform,opacity] duration-200',
        isDrag ? 'scale-x-[0.72] scale-y-[0.7]' : 'scale-100',
      ]}
      style={`background: radial-gradient(ellipse at center, ${activeLed}${isOverdrive ? '80' : '4c'} 0%, ${aura.ringSecondary}22 60%, transparent 100%); opacity: ${isDrag ? 0.36 : Math.min(1, 0.72 + clampedVu * 0.28)}; filter: blur(2px);`}
    ></div>
  {/if}

  <!-- 听歌律动 / 超频 / 守护态背景光环 -->
  {#if isGroove || isOverdrive || isGuard || clampedVu > 0.08}
    <div
      aria-hidden="true"
      class="pointer-events-none absolute inset-x-3 top-4 bottom-5 rounded-full transition-opacity duration-200"
      style={`background: radial-gradient(circle at 50% 42%, ${activeLed}38 0%, ${aura.ringPrimary}16 52%, transparent 74%); opacity: ${Math.min(0.95, isOverdrive ? 0.85 : isGuard ? 0.72 : 0.3 + clampedVu * 0.65)};`}
    ></div>
  {/if}

  {#if isOverdrive}
    <svg
      viewBox="0 0 200 200"
      class="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
      aria-hidden="true"
    >
      <ellipse
        cx="100"
        cy="104"
        rx="74"
        ry="82"
        fill="none"
        stroke={aura.ringSecondary}
        stroke-width="1.2"
        stroke-dasharray="6 5"
        opacity="0.52"
      />
    </svg>
  {/if}

  <!-- 拖拽惯性倾角与左右镜像层（柔润弹簧回正阻尼） -->
  <div
    class="relative h-full w-full origin-center transition-transform duration-150 ease-out will-change-transform"
    style={spriteStageStyle}
  >
    <!-- 2.5D 姿态物理动效层（呼吸 / 步频弹跳 / 听歌律动 / 拖拽摇摆 / 贴边探头 / 落地果冻回弹；隐藏休眠时彻底冻结） -->
    <div
      class={[
        'pet-sprite-motion relative flex h-full w-full items-end justify-center will-change-transform',
        !motionDisabled && isWalk && 'pet-sprite-walk',
        !motionDisabled && isGroove && 'pet-sprite-groove',
        !motionDisabled && isDrag && 'pet-sprite-drag',
        !motionDisabled &&
          (pose === 'idle' || isWave || isGuard || isShush || isSitSleep) &&
          'pet-sprite-breathe',
        !motionDisabled && isDockTop && 'pet-sprite-dock-top',
        !motionDisabled && isDockSide && 'pet-sprite-dock-side',
        !motionDisabled && isHappy && 'pet-sprite-happy',
        !motionDisabled && justLanded && 'pet-sprite-land',
      ]}
    >
      {#if petSpriteSrc}
        <img
          src={petSpriteSrc}
          alt={ariaLabel}
          draggable="false"
          decoding="async"
          class="pointer-events-none h-full w-full object-contain object-bottom"
          style="filter: drop-shadow(0 4px 10px rgba(8, 13, 28, 0.32));"
        />
      {/if}
    </div>
  </div>

  <!-- 情境氛围微点缀（开心星光 / 深夜微眠月亮） -->
  {#if isHappy || (isSitSleep && isNightSleep)}
    <svg
      viewBox="0 0 200 200"
      class="pointer-events-none absolute inset-0 z-20 h-full w-full overflow-visible"
      aria-hidden="true"
    >
      {#if isHappy}
        <path
          d="M156 26 C156 23 160 22 162 25 C164 22 168 23 168 26 C168 30 162 34 162 34 C162 34 156 30 156 26 Z"
          fill={p.blush}
          opacity="0.95"
        />
        <polygon
          points="36,24 37.6,28.2 41.8,29.8 37.6,31.4 36,35.6 34.4,31.4 30.2,29.8 34.4,28.2"
          fill={aura.sparkle}
        />
      {:else if isSitSleep && isNightSleep}
        <path
          d="M158 24 A7.5 7.5 0 1 0 168 34 A5.8 5.8 0 1 1 158 24 Z"
          fill={p.broochGlow}
          opacity="0.92"
        />
      {/if}
    </svg>
  {/if}
</div>

<style>
  .pet-sprite-motion {
    transform-origin: 50% 94%;
  }

  .pet-sprite-breathe {
    animation: pet-breathe 3.4s ease-in-out infinite;
  }

  .pet-sprite-walk {
    animation: pet-sprite-walk-cycle 0.48s ease-in-out infinite;
  }

  .pet-sprite-groove {
    animation: pet-groove 0.84s ease-in-out infinite;
  }

  .pet-sprite-drag {
    transform-origin: 50% 16%;
    animation: pet-dangle-sway 1.1s ease-in-out infinite;
  }

  .pet-sprite-dock-top {
    /* 锚定在前臂搭沿基线（y=365/420≈86.9%），呼吸微探时双手始终紧贴悬浮窗顶沿不悬空 */
    transform-origin: 50% 87%;
    animation: pet-dock-peek 3.2s ease-in-out infinite;
  }

  .pet-sprite-dock-side {
    /* 锚定在垂直贴墙切线与扶窗双手交点（x=334/420≈79.5%, y≈48%），镜像翻转后自动对称锚定 */
    transform-origin: 79.5% 48%;
    animation: pet-dock-side 3.2s ease-in-out infinite;
  }

  .pet-sprite-happy {
    animation: pet-happy 0.5s cubic-bezier(0.22, 1.35, 0.36, 1) infinite alternate;
  }

  .pet-sprite-land {
    animation: pet-jelly-land 0.34s cubic-bezier(0.22, 1.4, 0.36, 1);
  }

  @keyframes pet-breathe {
    0%,
    100% {
      transform: translateY(0px) scaleY(1);
    }
    50% {
      transform: translateY(-2px) scaleY(1.012);
    }
  }

  @keyframes pet-groove {
    0%,
    100% {
      transform: translateY(0px) rotate(-2deg);
    }
    50% {
      transform: translateY(-3.5px) rotate(2.2deg);
    }
  }

  @keyframes pet-dangle-sway {
    0%,
    100% {
      transform: rotate(-3.5deg);
    }
    50% {
      transform: rotate(3.5deg);
    }
  }

  @keyframes pet-dock-peek {
    0%,
    100% {
      transform: scaleY(1) rotate(0deg);
    }
    50% {
      transform: scaleY(1.018) rotate(-0.7deg);
    }
  }

  @keyframes pet-dock-side {
    0%,
    100% {
      transform: rotate(0deg) scaleY(1);
    }
    50% {
      transform: rotate(-0.9deg) scaleY(1.014);
    }
  }

  @keyframes pet-happy {
    0% {
      transform: translateY(0px) scale(1);
    }
    100% {
      transform: translateY(-4.5px) scale(1.025);
    }
  }

  @keyframes pet-sprite-walk-cycle {
    0%,
    100% {
      transform: translateY(0px) rotate(-2.2deg) scaleY(0.99);
    }
    25% {
      transform: translateY(-5px) rotate(0deg) scaleY(1.015);
    }
    50% {
      transform: translateY(0px) rotate(2.2deg) scaleY(0.99);
    }
    75% {
      transform: translateY(-5px) rotate(0deg) scaleY(1.015);
    }
  }

  @keyframes pet-jelly-land {
    0% {
      transform: scaleX(1) scaleY(1);
    }
    32% {
      transform: scaleX(1.075) scaleY(0.925);
    }
    68% {
      transform: scaleX(0.97) scaleY(1.035);
    }
    100% {
      transform: scaleX(1) scaleY(1);
    }
  }

  :global(:root[data-motion-style='minimal']) :is(
      .pet-sprite-breathe,
      .pet-sprite-walk,
      .pet-sprite-groove,
      .pet-sprite-drag,
      .pet-sprite-dock-top,
      .pet-sprite-dock-side,
      .pet-sprite-happy,
      .pet-sprite-land
    ) {
    animation: none;
  }
</style>
