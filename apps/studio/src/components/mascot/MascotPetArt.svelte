<script lang="ts">
import type { MascotExpression, MascotPersonaId, StudioThemeId } from '../../lib/types';
import {
  ANIME_PERSONA_PALETTES,
  clampGazeOffset,
  type MascotFacing,
  type MascotPose,
  THEME_AURA_PALETTES,
} from './mascot-art-palettes';
import { MIA_PET_SPRITES } from './mia-sprites';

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
  gazeX,
  gazeY,
  dragTiltDeg,
  reducedMotion,
  paused = false,
  isNightSleep = false,
  ariaLabel,
}: Props = $props();

const uid = $props.id();

let p = $derived(ANIME_PERSONA_PALETTES[persona]);
let aura = $derived(THEME_AURA_PALETTES[theme]);
let clampedVu = $derived(audioReactive ? Math.max(0, Math.min(1, vuLevel)) : 0);
let activeLed = $derived(ledColorHex || p.defaultLedHex);
let gx = $derived(clampGazeOffset(gazeX, 2.2));
let gy = $derived(clampGazeOffset(gazeY, 1.5));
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

let ledOpacity = $derived(isOverdrive ? 0.96 : isGuard ? 0.88 : 0.5 + clampedVu * 0.45);
let flipScaleX = $derived(facing === 'left' ? -1 : 1);
let stageTransform = $derived(
  `translate(100, 114) rotate(${clampedTilt}) scale(${flipScaleX}, 1) translate(-100, -114)`,
);

let isMiaSprite = $derived(persona === 'mia');
let miaPetSrc = $derived(MIA_PET_SPRITES[pose]);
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

{#if isMiaSprite}
  <!-- 原创商业级日系赛璐璐 11 姿态透明 WebP 桌面桌宠（2.5D 呼吸 + 惯性摆角 + 落地果冻回弹 + 实时 LED 音频光环） -->
  <div
    class="relative flex h-full w-full items-end justify-center overflow-visible select-none"
    data-mascot-renderer="webp"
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
        <img
          src={miaPetSrc}
          alt={ariaLabel}
          draggable="false"
          decoding="async"
          class="pointer-events-none h-full w-full object-contain object-bottom"
          style="filter: drop-shadow(0 4px 10px rgba(8, 13, 28, 0.32));"
        />
      </div>
    </div>

    <!-- 情境氛围微点缀（开心星光 / 深夜微眠月亮 / 守护态光圈） -->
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
{:else}
<!-- 现代日系 3 头身全身精致二次元 SD 桌宠（清晰头肩腰裙与腿部袜鞋结构，11 种联动姿态） -->
<svg
  viewBox="0 0 200 220"
  class="h-full w-full overflow-visible"
  role="img"
  aria-label={ariaLabel}
>
  <defs>
    <linearGradient id={`${uid}-hair`} x1="20%" y1="0%" x2="80%" y2="100%">
      <stop offset="0%" stop-color={p.hairTop} />
      <stop offset="52%" stop-color={p.hairMid} />
      <stop offset="100%" stop-color={p.hairTip} />
    </linearGradient>

    <linearGradient id={`${uid}-hair-back`} x1="50%" y1="0%" x2="50%" y2="100%">
      <stop offset="0%" stop-color={p.hairMid} />
      <stop offset="68%" stop-color={p.hairTip} />
      <stop offset="100%" stop-color={p.hairShadow} />
    </linearGradient>

    <linearGradient id={`${uid}-skin`} x1="40%" y1="0%" x2="60%" y2="100%">
      <stop offset="0%" stop-color={p.skinLight} />
      <stop offset="75%" stop-color={p.skinBase} />
      <stop offset="100%" stop-color={p.skinShadow} />
    </linearGradient>

    <linearGradient id={`${uid}-iris`} x1="50%" y1="0%" x2="50%" y2="100%">
      <stop offset="0%" stop-color={p.eyeUpper} />
      <stop offset="55%" stop-color={p.eyeMid} />
      <stop offset="100%" stop-color={p.eyeLower} />
    </linearGradient>

    <linearGradient id={`${uid}-jacket`} x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color={p.jacketMain} />
      <stop offset="100%" stop-color={p.jacketShadow} />
    </linearGradient>

    <linearGradient id={`${uid}-skirt`} x1="0%" y1="0%" x2="0%" y2="100%">
      <stop offset="0%" stop-color={p.skirtMain} />
      <stop offset="100%" stop-color={p.skirtShadow} />
    </linearGradient>

    <linearGradient id={`${uid}-hp`} x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color={p.hpShellLight} />
      <stop offset="100%" stop-color={p.hpShellShade} />
    </linearGradient>

    <radialGradient id={`${uid}-blush`} cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color={p.blush} stop-opacity="0.54" />
      <stop offset="100%" stop-color={p.blush} stop-opacity="0" />
    </radialGradient>

    <radialGradient id={`${uid}-ground-aura`} cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color={activeLed} stop-opacity={isOverdrive ? '0.45' : '0.26'} />
      <stop offset="65%" stop-color={aura.ringSecondary} stop-opacity="0.1" />
      <stop offset="100%" stop-color={aura.ringSecondary} stop-opacity="0" />
    </radialGradient>
  </defs>

  <!-- 脚底柔光投影与声学主题微光环（扒窗/拎起时淡化隐藏） -->
  {#if !isDockTop && !isDockSide}
    <ellipse
      cx="100"
      cy={isSitSleep ? '194' : '207'}
      rx={isDrag ? '28' : '44'}
      ry={isDrag ? '6' : '9.5'}
      fill={`url(#${uid}-ground-aura)`}
      opacity={isDrag ? '0.35' : '0.95'}
    />
  {/if}

  {#if isOverdrive}
    <ellipse
      cx="100"
      cy="118"
      rx="72"
      ry="86"
      fill="none"
      stroke={aura.ringSecondary}
      stroke-width="1"
      stroke-dasharray="6 5"
      opacity="0.45"
    />
  {/if}

  <g transform={stageTransform}>
    <g
      class={[
        'pet-root',
        !motionDisabled && isWalk && 'pet-walk-bob',
        !motionDisabled && isGroove && 'pet-groove-bob',
        !motionDisabled && isDrag && 'pet-drag-sway',
        !motionDisabled && (pose === 'idle' || isWave || isGuard || isShush) && 'pet-idle-breathe',
        !motionDisabled && isDockTop && 'pet-dock-peek',
        !motionDisabled && isDockSide && 'pet-dock-side-peek',
        !motionDisabled && isHappy && 'pet-happy-bounce',
      ]}
    >
      {#if isDockTop}
        <!-- ================= 姿态：趴在悬浮窗顶边沿好奇探头（双手搭沿 + 双马尾垂落） ================= -->
        <g transform="translate(0, 42)">
          <!-- 垂落双马尾 -->
          <g class={[!reducedMotion && 'twintail-sway']}>
            <path
              d="M57 74 C36 86 30 116 36 146 C42 134 45 122 50 110 C47 125 50 139 58 149 C62 132 63 114 66 96 Z"
              fill={`url(#${uid}-hair-back)`}
              stroke={p.line}
              stroke-width="0.72"
            />
            <path
              d="M143 74 C164 86 170 116 164 146 C158 134 155 122 150 110 C153 125 150 139 142 149 C138 132 137 114 134 96 Z"
              fill={`url(#${uid}-hair-back)`}
              stroke={p.line}
              stroke-width="0.72"
            />
          </g>
          <!-- 趴在窗沿上的水手领肩部与微露半身 -->
          <path
            d="M58 128 C60 114 73 108 100 108 C127 108 140 114 142 128 L146 142 L54 142 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.75"
          />
          <path
            d="M74 109 L100 129 L126 109 L134 118 L120 132 L100 128 L80 132 L66 118 Z"
            fill={p.collarBase}
            stroke={p.line}
            stroke-width="0.65"
          />
          <polygon
            points="100,122 104.5,126.5 100,131 95.5,126.5"
            fill={p.broochGold}
            stroke={p.line}
            stroke-width="0.55"
          />
        </g>
      {:else if isDockSide}
        <!-- ================= 姿态：扶住悬浮窗左侧/右侧边沿探出半身偷看 ================= -->
        <g transform="translate(8, 18)">
          <!-- 侧探双马尾自然飘荡 -->
          <g class={[!reducedMotion && 'twintail-sway']}>
            <path
              d="M58 66 C34 76 24 108 32 144 C39 132 45 118 52 104 C50 120 53 136 62 148 C65 130 66 110 68 92 Z"
              fill={`url(#${uid}-hair-back)`}
              stroke={p.line}
              stroke-width="0.72"
            />
            <path
              d="M140 66 C158 76 164 104 156 132 C150 122 147 110 143 96 Z"
              fill={`url(#${uid}-hair-back)`}
              stroke={p.line}
              stroke-width="0.72"
            />
          </g>
          <!-- 侧身微倾短外套与百褶裙 -->
          <path
            d="M72 118 C64 128 62 144 65 156 L124 154 C128 140 127 126 118 118 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.75"
          />
          <path
            d="M74 118 L96 136 L118 118 L124 125 L112 138 L96 134 L80 138 L68 125 Z"
            fill={p.collarBase}
            stroke={p.line}
            stroke-width="0.65"
          />
          <path
            d="M66 154 L122 152 L128 176 C108 182 82 182 60 176 Z"
            fill={`url(#${uid}-skirt)`}
            stroke={p.line}
            stroke-width="0.72"
          />
        </g>
      {:else}
        <!-- ================= 全身 3 头身标准躯干、后发、百褶裙与可动双腿 ================= -->
        <!-- 飘逸双马尾 / 后发层 -->
        <g class={[!reducedMotion && (isWalk ? 'twintail-walk' : 'twintail-sway')]}>
          {#if persona === 'mia'}
            <path
              d="M58 64 C34 74 23 108 29 144 C33 156 39 164 46 170 C44 152 46 136 52 120 C50 136 53 151 60 162 C64 144 65 122 67 98 Z"
              fill={`url(#${uid}-hair-back)`}
              stroke={p.line}
              stroke-width="0.72"
              stroke-linejoin="round"
            />
            <path
              d="M142 64 C166 74 177 108 171 144 C167 156 161 164 154 170 C156 152 154 136 148 120 C150 136 147 151 140 162 C136 144 135 122 133 98 Z"
              fill={`url(#${uid}-hair-back)`}
              stroke={p.line}
              stroke-width="0.72"
              stroke-linejoin="round"
            />
            <!-- 发带蝴蝶结 -->
            <path d="M58 62 L46 55 L49 69 Z M58 62 L46 70 L55 75 Z" fill={p.ribbon} stroke={p.line} stroke-width="0.55" />
            <path d="M142 62 L154 55 L151 69 Z M142 62 L154 70 L145 75 Z" fill={p.ribbon} stroke={p.line} stroke-width="0.55" />
          {:else if persona === 'haru'}
            <path
              d="M56 62 C44 82 43 114 54 134 L146 134 C157 114 156 82 144 62 Z"
              fill={`url(#${uid}-hair-back)`}
              stroke={p.line}
              stroke-width="0.72"
            />
          {:else}
            <path
              d="M55 60 C42 96 42 142 52 174 L148 174 C158 142 158 96 145 60 Z"
              fill={`url(#${uid}-hair-back)`}
              stroke={p.line}
              stroke-width="0.72"
            />
          {/if}
        </g>

        <!-- 可动双腿、中筒袜与小皮鞋 -->
        {#if isSitSleep}
          <!-- 坐姿轻晃小腿 -->
          <g class={[!reducedMotion && 'leg-sit-left']}>
            <path d="M84 166 L76 190 L86 192 L95 168 Z" fill={`url(#${uid}-skin)`} stroke={p.line} stroke-width="0.65" />
            <path d="M77 183 L74 196 L85 198 L88 185 Z" fill={p.sockMain} stroke={p.line} stroke-width="0.65" />
            <path d="M75 186 L87 188" stroke={p.sockStripe} stroke-width="1.3" />
            <ellipse cx="78" cy="199" rx="8.5" ry="5" fill={p.shoeMain} stroke={p.line} stroke-width="0.65" />
          </g>
          <g class={[!reducedMotion && 'leg-sit-right']}>
            <path d="M116 166 L124 190 L114 192 L105 168 Z" fill={`url(#${uid}-skin)`} stroke={p.line} stroke-width="0.65" />
            <path d="M123 183 L126 196 L115 198 L112 185 Z" fill={p.sockMain} stroke={p.line} stroke-width="0.65" />
            <path d="M125 186 L113 188" stroke={p.sockStripe} stroke-width="1.3" />
            <ellipse cx="122" cy="199" rx="8.5" ry="5" fill={p.shoeMain} stroke={p.line} stroke-width="0.65" />
          </g>
        {:else}
          <!-- 站立 / 漫步交替 / 拖拽空中轻晃双腿 -->
          <g
            class={[
              'leg-left',
              !reducedMotion && isWalk && 'leg-walk-left',
              !reducedMotion && isDrag && 'leg-dangle-left',
            ]}
          >
            <path d="M84 166 L81 196 L92 196 L95 166 Z" fill={`url(#${uid}-skin)`} stroke={p.line} stroke-width="0.65" />
            <path d="M81 180 L80 201 L92 201 L92.5 180 Z" fill={p.sockMain} stroke={p.line} stroke-width="0.65" />
            <line x1="81" y1="183.5" x2="92.3" y2="183.5" stroke={p.sockStripe} stroke-width="1.3" />
            <path
              d="M78 201 C78 197 92 197 93 202 C93 207 79 207.5 78 204 Z"
              fill={p.shoeMain}
              stroke={p.line}
              stroke-width="0.68"
            />
          </g>

          <g
            class={[
              'leg-right',
              !reducedMotion && isWalk && 'leg-walk-right',
              !reducedMotion && isDrag && 'leg-dangle-right',
            ]}
          >
            <path d="M105 166 L108 196 L119 196 L116 166 Z" fill={`url(#${uid}-skin)`} stroke={p.line} stroke-width="0.65" />
            <path d="M107.5 180 L108 201 L120 201 L119 180 Z" fill={p.sockMain} stroke={p.line} stroke-width="0.65" />
            <line x1="107.8" y1="183.5" x2="119" y2="183.5" stroke={p.sockStripe} stroke-width="1.3" />
            <path
              d="M107 202 C108 197 122 197 122 201 C121 207.5 107 207 107 202 Z"
              fill={p.shoeMain}
              stroke={p.line}
              stroke-width="0.68"
            />
          </g>
        {/if}

        <!-- 清晰腰线与声学百褶裙 -->
        <path
          d="M78 148 L122 148 L131 172 C112 178 88 178 69 172 Z"
          fill={`url(#${uid}-skirt)`}
          stroke={p.line}
          stroke-width="0.72"
          stroke-linejoin="round"
        />
        <!-- 百褶裙暗折线与底边装饰条 -->
        <path
          d="M86 150 L82 173 M100 150 L100 175 M114 150 L118 173"
          stroke={p.line}
          stroke-width="0.55"
          opacity="0.65"
        />
        <path
          d="M71 167.5 Q100 173 129 167.5"
          fill="none"
          stroke={p.collarStripe}
          stroke-width="1.2"
          opacity="0.85"
        />

        <!-- 纤细颈部与水手领短外套上身 -->
        <path
          d="M93 108 L93 120 C93 123 107 123 107 120 L107 108 Z"
          fill={`url(#${uid}-skin)`}
          stroke={p.line}
          stroke-width="0.6"
        />
        <path
          d="M74 123 C79 117 91 116 100 116 C109 116 121 117 126 123 L123 151 L77 151 Z"
          fill={`url(#${uid}-jacket)`}
          stroke={p.line}
          stroke-width="0.75"
          stroke-linejoin="round"
        />
        <!-- 水手领与暖琥珀 VDSF 胸针 -->
        <path
          d="M78 117 L100 137 L122 117 L128 124 L117 139 L100 135 L83 139 L72 124 Z"
          fill={p.collarBase}
          stroke={p.line}
          stroke-width="0.65"
          stroke-linejoin="round"
        />
        <path
          d="M76 125 L84 135 L98 133 M124 125 L116 135 L102 133"
          fill="none"
          stroke={p.collarStripe}
          stroke-width="1.15"
          stroke-linecap="round"
        />
        <path
          d="M100 135 L91 147 L96 149 L100 140 L104 149 L109 147 Z"
          fill={p.ribbon}
          stroke={p.line}
          stroke-width="0.55"
        />
        <polygon
          points="100,130.5 104.5,135 100,139.5 95.5,135"
          fill={p.broochGold}
          stroke={p.line}
          stroke-width="0.55"
        />

        <!-- 独立可动左右臂与手势（随 11 种姿态精准切换） -->
        {#if isGroove}
          <!-- 左手自然轻摆，右手抬起轻扶耳机 -->
          <path
            d="M75 124 C67 132 65 144 68 153 L75 151 C74 143 75 134 79 128 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="71" cy="154" r="4.2" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          <path
            d="M124 124 C138 118 148 102 146 86 L138 87 C139 99 132 110 121 117 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="142" cy="84" r="4.5" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
        {:else if isWave}
          <!-- 左手轻放身侧，右手高举挥手打招呼/告别 -->
          <path
            d="M75 124 C68 134 67 146 70 154 L76 152 C75 144 76 135 79 129 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="72.5" cy="154.5" r="4" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          <g class={[!reducedMotion && 'arm-wave']}>
            <path
              d="M124 123 C139 114 150 96 153 78 L145 77 C142 92 133 106 121 116 Z"
              fill={`url(#${uid}-jacket)`}
              stroke={p.line}
              stroke-width="0.68"
            />
            <circle cx="150" cy="74" r="5" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          </g>
        {:else if isGuard}
          <!-- 双手轻捂双侧耳罩（大音量护耳 / 存储保护 / OTA 守护） -->
          <path
            d="M75 124 C60 116 51 101 52 86 L60 86 C60 98 67 109 78 117 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="56" cy="84" r="4.6" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          <path
            d="M125 124 C140 116 149 101 148 86 L140 86 C140 98 133 109 122 117 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="144" cy="84" r="4.6" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
        {:else if isShush}
          <!-- 左手扶耳，右手食指轻抵唇边「嘘」 -->
          <path
            d="M75 124 C62 117 55 104 56 90 L63 90 C63 101 69 110 78 117 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="59" cy="88" r="4.3" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          <path
            d="M124 125 C124 134 114 138 103 128 L106 119 C114 126 118 124 120 118 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
        {:else if isHappy}
          <!-- 双手轻举比心欢呼 -->
          <path
            d="M75 123 C65 118 61 106 66 96 L73 99 C70 106 72 113 79 117 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="69" cy="95" r="4.3" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          <path
            d="M125 123 C135 118 139 106 134 96 L127 99 C130 106 128 113 121 117 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="131" cy="95" r="4.3" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
        {:else if isDrag}
          <!-- 被拎起时双臂微微张开平衡 -->
          <path
            d="M75 123 C62 126 55 135 55 144 L62 145 C63 138 68 132 78 129 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="58" cy="146" r="4.2" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          <path
            d="M125 123 C138 126 145 135 145 144 L138 145 C137 138 132 132 122 129 Z"
            fill={`url(#${uid}-jacket)`}
            stroke={p.line}
            stroke-width="0.68"
          />
          <circle cx="142" cy="146" r="4.2" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
        {:else}
          <!-- 待机 / 漫步摆臂 / 坐姿双臂 -->
          <g class={[!reducedMotion && isWalk && 'arm-walk-left']}>
            <path
              d="M75 123 C67 132 66 144 69 154 L76 152 C74 144 75 135 79 129 Z"
              fill={`url(#${uid}-jacket)`}
              stroke={p.line}
              stroke-width="0.68"
            />
            <circle cx="72" cy="154.5" r="4.1" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          </g>
          <g class={[!reducedMotion && isWalk && 'arm-walk-right']}>
            <path
              d="M125 123 C133 132 134 144 131 154 L124 152 C126 144 125 135 121 129 Z"
              fill={`url(#${uid}-jacket)`}
              stroke={p.line}
              stroke-width="0.68"
            />
            <circle cx="128" cy="154.5" r="4.1" fill={p.skinBase} stroke={p.line} stroke-width="0.6" />
          </g>
        {/if}
      {/if}

      <!-- ================= 精致日系二次元头部（3 头身优雅比例，非幼童圆球头） ================= -->
      <g transform={isDockTop ? 'translate(0, 42)' : isDockSide ? 'translate(8, 18)' : ''}>
        <!-- 头戴耳机头梁 -->
        <path
          d="M52 74 C52 30 74 16 100 16 C126 16 148 30 148 74"
          fill="none"
          stroke={`url(#${uid}-hp)`}
          stroke-width="6"
          stroke-linecap="round"
        />
        <path
          d="M52 74 C52 30 74 16 100 16 C126 16 148 30 148 74"
          fill="none"
          stroke={p.line}
          stroke-width="0.72"
        />
        <path
          d="M78 18.2 C90 15.8 110 15.8 122 18.2"
          fill="none"
          stroke={activeLed}
          stroke-width="1.6"
          stroke-linecap="round"
          opacity={ledOpacity}
        />

        {#if persona === 'luna'}
          <path d="M63 32 L68 14 L81 24 Z" fill={p.jacketMain} stroke={p.line} stroke-width="0.7" />
          <path d="M67 29 L70 19 L77 25 Z" fill={activeLed} opacity="0.65" />
          <path d="M137 32 L132 14 L119 24 Z" fill={p.jacketMain} stroke={p.line} stroke-width="0.7" />
          <path d="M133 29 L130 19 L123 25 Z" fill={activeLed} opacity="0.65" />
        {/if}

        <!-- 尖下巴精致日系脸廓 -->
        <path
          d="M66 64 C65 81 69 96 80 106 C87 112 94 115.5 100 116 C106 115.5 113 112 120 106 C131 96 135 81 134 64 C133 44 120 34 100 34 C80 34 67 44 66 64 Z"
          fill={`url(#${uid}-skin)`}
          stroke={p.line}
          stroke-width="0.72"
        />

        <!-- 柔和腮红 -->
        <ellipse
          cx="79"
          cy="93"
          rx="8.5"
          ry="4.5"
          fill={`url(#${uid}-blush)`}
          opacity={isHappy || isGroove || isDockTop || isDockSide ? '0.92' : '0.52'}
        />
        <ellipse
          cx="121"
          cy="93"
          rx="8.5"
          ry="4.5"
          fill={`url(#${uid}-blush)`}
          opacity={isHappy || isGroove || isDockTop || isDockSide ? '0.92' : '0.52'}
        />

        <!-- 多层宝石星眸 -->
        <g class={[!reducedMotion && !isSitSleep && !isHappy && 'pet-eye-blink']}>
          {#if isHappy}
            <path d="M74 84 Q82.5 75.5 91 83.5" fill="none" stroke={p.eyeLash} stroke-width="2" stroke-linecap="round" />
            <path d="M109 83.5 Q117.5 75.5 126 84" fill="none" stroke={p.eyeLash} stroke-width="2" stroke-linecap="round" />
          {:else if isSitSleep && isNightSleep}
            <path d="M74 84 Q82.5 89 91 84" fill="none" stroke={p.eyeLash} stroke-width="1.55" stroke-linecap="round" />
            <path d="M109 84 Q117.5 89 126 84" fill="none" stroke={p.eyeLash} stroke-width="1.55" stroke-linecap="round" />
          {:else}
            <!-- 左眼 -->
            <path d="M74.5 75.5 Q82.5 72 90 75" fill="none" stroke={p.lineSoft} stroke-width="0.55" stroke-linecap="round" />
            <path
              d="M73.5 82.5 C75.5 76 87 76 90.5 82.2 C89.5 89 76 89.5 73.5 82.5 Z"
              fill="#ffffff"
            />
            <g transform={`translate(${gx}, ${gy})`}>
              <ellipse cx="82.5" cy="83.4" rx="5.6" ry={isDrag ? '6.9' : '6.5'} fill={`url(#${uid}-iris)`} />
              <ellipse cx="82.5" cy="83.2" rx={isDrag ? '2.2' : '2.8'} ry={isDrag ? '2.8' : '3.3'} fill={p.eyePupil} />
              <path d="M78.6 86.2 Q82.5 89.6 86.4 86.2 Q82.5 87.6 78.6 86.2 Z" fill={p.eyeCrescent} opacity="0.92" />
              <polygon points="79.9,78.4 80.6,79.8 82,80.4 80.6,81 79.9,82.4 79.2,81 77.8,80.4 79.2,79.8" fill="#ffffff" />
              <circle cx="85.4" cy="85.6" r="1.05" fill="#ffffff" opacity="0.92" />
            </g>
            <path d="M71.5 82.2 C74.5 75.2 86.5 74.8 91.5 81.4 C87.5 77.4 76.8 77.5 73 83.2 Z" fill={p.eyeLash} />

            <!-- 右眼 -->
            <path d="M110 75 Q117.5 72 125.5 75.5" fill="none" stroke={p.lineSoft} stroke-width="0.55" stroke-linecap="round" />
            <path
              d="M109.5 82.2 C113 76 124.5 76 126.5 82.5 C124 89.5 110.5 89 109.5 82.2 Z"
              fill="#ffffff"
            />
            <g transform={`translate(${gx}, ${gy})`}>
              <ellipse cx="117.5" cy="83.4" rx="5.6" ry={isDrag ? '6.9' : '6.5'} fill={`url(#${uid}-iris)`} />
              <ellipse cx="117.5" cy="83.2" rx={isDrag ? '2.2' : '2.8'} ry={isDrag ? '2.8' : '3.3'} fill={p.eyePupil} />
              <path d="M113.6 86.2 Q117.5 89.6 121.4 86.2 Q117.5 87.6 113.6 86.2 Z" fill={p.eyeCrescent} opacity="0.92" />
              <polygon points="115.1,78.4 115.8,79.8 117.2,80.4 115.8,81 115.1,82.4 114.4,81 113,80.4 114.4,79.8" fill="#ffffff" />
              <circle cx="120.4" cy="85.6" r="1.05" fill="#ffffff" opacity="0.92" />
            </g>
            <path d="M128.5 82.2 C125.5 75.2 113.5 74.8 108.5 81.4 C112.5 77.4 123.2 77.5 127 83.2 Z" fill={p.eyeLash} />
          {/if}
        </g>

        <!-- 嘴型表情 -->
        {#if isHappy || isWave}
          <path d="M95 101.5 Q100 106.8 105 101.5 Q100 103 95 101.5 Z" fill={p.lip} stroke={p.line} stroke-width="0.52" />
        {:else if isDrag}
          <ellipse cx="100" cy="102.5" rx="2.7" ry="3.2" fill={p.lip} stroke={p.line} stroke-width="0.55" />
        {:else if isShush}
          <circle cx="100" cy="102" r="2" fill={p.lip} />
        {:else if isGuard}
          <path d="M96.5 103 Q100 101.5 103.5 103" fill="none" stroke={p.line} stroke-width="0.85" stroke-linecap="round" />
        {:else}
          <path d="M95.8 101.8 Q100 105 104.2 101.8" fill="none" stroke={p.lip} stroke-width="0.95" stroke-linecap="round" />
        {/if}

        <!-- 多层次前发、修容侧鬓与天使光环发丝高光 -->
        <path
          d="M60 76 C58 46 72 24 100 24 C128 24 142 46 140 76 C137 60 130 46 124 41 C125 53 122 64 117 72 C116 59 111 49 105 44 C105 57 101 67 96 74 C94 61 91 51 86 45 C83 58 79 67 73 73 C72 60 69 51 67 46 C64 56 62 66 60 76 Z"
          fill={`url(#${uid}-hair)`}
          stroke={p.line}
          stroke-width="0.7"
          stroke-linejoin="round"
        />
        <path
          d="M62 68 C58 88 60 110 69 124 C70 110 70 93 68 78 Z"
          fill={`url(#${uid}-hair)`}
          stroke={p.line}
          stroke-width="0.65"
        />
        <path
          d="M138 68 C142 88 140 110 131 124 C130 110 130 93 132 78 Z"
          fill={`url(#${uid}-hair)`}
          stroke={p.line}
          stroke-width="0.65"
        />
        <!-- 天使光环高光 -->
        <path
          d="M72 51 Q82 44 92 48 L90 52 Q82 48 75 54 Z M104 47 Q115 44 127 52 L124 55 Q114 48 106 50 Z"
          fill={p.hairHighlight}
          opacity="0.82"
        />
        <path
          d="M100 24.5 C98 16 105 10 112 13.5 C107 15 104 18.5 104 24.5 Z"
          fill={p.hairTop}
          stroke={p.line}
          stroke-width="0.58"
        />

        <!-- 监听头戴耳机双耳罩（实时 LED 发光环） -->
        <rect x="46" y="67" width="15" height="33" rx="7.5" fill={`url(#${uid}-hp)`} stroke={p.line} stroke-width="0.7" />
        <rect x="57" y="71" width="5" height="25" rx="2.5" fill={p.hpCushion} />
        <rect x="49" y="73" width="5.8" height="21" rx="2.9" fill="none" stroke={activeLed} stroke-width="1.8" opacity={ledOpacity} />

        <rect x="139" y="67" width="15" height="33" rx="7.5" fill={`url(#${uid}-hp)`} stroke={p.line} stroke-width="0.7" />
        <rect x="138" y="71" width="5" height="25" rx="2.5" fill={p.hpCushion} />
        <rect x="145.2" y="73" width="5.8" height="21" rx="2.9" fill="none" stroke={activeLed} stroke-width="1.8" opacity={ledOpacity} />

        {#if isShush}
          <!-- 前景食指轻抵唇边 -->
          <path
            d="M98 101 C98 98.8 102 98.8 102 101 L102.5 114 C102.5 117 97.5 117 97.5 114 Z"
            fill={p.skinLight}
            stroke={p.line}
            stroke-width="0.62"
          />
        {/if}

        {#if isDockTop}
          <!-- 扒住悬浮窗顶边沿的精致双手（精准落在底边 y≈138） -->
          <g>
            <path
              d="M65 130 C64 123 76 123 78 130 L79 138 C76 141 66 141 64 137 Z"
              fill={p.skinLight}
              stroke={p.line}
              stroke-width="0.68"
            />
            <path d="M69 132 L69 138 M73 132 L73 138" stroke={p.lineSoft} stroke-width="0.55" stroke-linecap="round" />
            <path
              d="M122 130 C124 123 136 123 135 130 L136 137 C134 141 124 141 121 138 Z"
              fill={p.skinLight}
              stroke={p.line}
              stroke-width="0.68"
            />
            <path d="M127 132 L127 138 M131 132 L131 138" stroke={p.lineSoft} stroke-width="0.55" stroke-linecap="round" />
          </g>
        {:else if isDockSide}
          <!-- 扶住悬浮窗侧边沿的精致双手（靠近右侧边缘 x≈136） -->
          <g>
            <path
              d="M127 110 C134 108 140 114 138 121 C136 125 128 124 125 119 Z"
              fill={p.skinLight}
              stroke={p.line}
              stroke-width="0.68"
            />
            <path
              d="M129 136 C136 135 141 141 139 147 C137 151 129 150 126 145 Z"
              fill={p.skinLight}
              stroke={p.line}
              stroke-width="0.68"
            />
          </g>
        {/if}

        <!-- 情境氛围微点缀 -->
        {#if isHappy}
          <path
            d="M150 38 C150 35 154 34 156 37 C158 34 162 35 162 38 C162 42 156 46 156 46 C156 46 150 42 150 38 Z"
            fill={p.blush}
            opacity="0.92"
          />
          <polygon
            points="40,34 41.5,37.8 45.2,39.2 41.5,40.6 40,44.4 38.5,40.6 34.8,39.2 38.5,37.8"
            fill={aura.sparkle}
          />
        {:else if isSitSleep && isNightSleep}
          <path
            d="M154 32 A7.5 7.5 0 1 0 164 42 A5.8 5.8 0 1 1 154 32 Z"
            fill={p.broochGlow}
            opacity="0.9"
          />
        {:else if isGuard}
          <circle
            cx="100"
            cy="88"
            r="64"
            fill="none"
            stroke={activeLed}
            stroke-width="1"
            stroke-dasharray="4 4"
            opacity="0.45"
          />
        {/if}
      </g>
    </g>
  </g>
</svg>
{/if}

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

  .pet-root {
    transform-origin: 100px 202px;
  }

  .pet-idle-breathe {
    animation: pet-breathe 3.4s ease-in-out infinite;
  }

  .pet-walk-bob {
    animation: pet-walk-bob 0.46s ease-in-out infinite;
  }

  .pet-groove-bob {
    animation: pet-groove 0.85s ease-in-out infinite;
  }

  .pet-drag-sway {
    transform-origin: 100px 36px;
    animation: pet-dangle-sway 1.15s ease-in-out infinite;
  }

  .pet-dock-peek {
    transform-origin: 100px 180px;
    animation: pet-dock-peek 3.2s ease-in-out infinite;
  }

  .pet-dock-side-peek {
    transform-origin: 136px 132px;
    animation: pet-dock-side 3.2s ease-in-out infinite;
  }

  .pet-happy-bounce {
    animation: pet-happy 0.52s cubic-bezier(0.22, 1.35, 0.36, 1) infinite alternate;
  }

  .twintail-sway {
    transform-origin: 100px 58px;
    animation: pet-hair 4.2s ease-in-out infinite;
  }

  .twintail-walk {
    transform-origin: 100px 58px;
    animation: pet-hair-walk 0.46s ease-in-out infinite;
  }

  .pet-eye-blink {
    transform-origin: 100px 83px;
    animation: pet-blink 4.8s ease-in-out infinite;
  }

  .leg-left {
    transform-origin: 88px 168px;
  }

  .leg-right {
    transform-origin: 112px 168px;
  }

  .leg-walk-left {
    animation: leg-stride-a 0.46s ease-in-out infinite;
  }

  .leg-walk-right {
    animation: leg-stride-b 0.46s ease-in-out infinite;
  }

  .leg-dangle-left {
    animation: leg-dangle-a 0.65s ease-in-out infinite;
  }

  .leg-dangle-right {
    animation: leg-dangle-b 0.65s ease-in-out infinite;
  }

  .leg-sit-left {
    transform-origin: 88px 168px;
    animation: leg-sit-a 2.1s ease-in-out infinite;
  }

  .leg-sit-right {
    transform-origin: 112px 168px;
    animation: leg-sit-b 2.1s ease-in-out infinite;
  }

  .arm-walk-left {
    transform-origin: 76px 124px;
    animation: arm-swing-a 0.46s ease-in-out infinite;
  }

  .arm-walk-right {
    transform-origin: 124px 124px;
    animation: arm-swing-b 0.46s ease-in-out infinite;
  }

  .arm-wave {
    transform-origin: 124px 122px;
    animation: arm-wave-hi 0.55s ease-in-out infinite;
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

  @keyframes pet-walk-bob {
    0%,
    100% {
      transform: translateY(0px);
    }
    50% {
      transform: translateY(-4.5px);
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

  @keyframes pet-hair {
    0%,
    100% {
      transform: rotate(-1.2deg);
    }
    50% {
      transform: rotate(1.2deg);
    }
  }

  @keyframes pet-hair-walk {
    0%,
    100% {
      transform: rotate(-4deg);
    }
    50% {
      transform: rotate(4deg);
    }
  }

  @keyframes pet-blink {
    0%,
    44%,
    48%,
    100% {
      transform: scaleY(1);
    }
    46% {
      transform: scaleY(0.08);
    }
  }

  @keyframes leg-stride-a {
    0%,
    100% {
      transform: rotate(-16deg);
    }
    50% {
      transform: rotate(16deg);
    }
  }

  @keyframes leg-stride-b {
    0%,
    100% {
      transform: rotate(16deg);
    }
    50% {
      transform: rotate(-16deg);
    }
  }

  @keyframes leg-dangle-a {
    0%,
    100% {
      transform: rotate(-12deg);
    }
    50% {
      transform: rotate(14deg);
    }
  }

  @keyframes leg-dangle-b {
    0%,
    100% {
      transform: rotate(14deg);
    }
    50% {
      transform: rotate(-12deg);
    }
  }

  @keyframes leg-sit-a {
    0%,
    100% {
      transform: rotate(-6deg);
    }
    50% {
      transform: rotate(7deg);
    }
  }

  @keyframes leg-sit-b {
    0%,
    100% {
      transform: rotate(7deg);
    }
    50% {
      transform: rotate(-6deg);
    }
  }

  @keyframes arm-swing-a {
    0%,
    100% {
      transform: rotate(14deg);
    }
    50% {
      transform: rotate(-14deg);
    }
  }

  @keyframes arm-swing-b {
    0%,
    100% {
      transform: rotate(-14deg);
    }
    50% {
      transform: rotate(14deg);
    }
  }

  @keyframes arm-wave-hi {
    0%,
    100% {
      transform: rotate(-8deg);
    }
    50% {
      transform: rotate(11deg);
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
      .pet-sprite-land,
      .pet-idle-breathe,
      .pet-walk-bob,
      .pet-groove-bob,
      .pet-drag-sway,
      .pet-dock-peek,
      .pet-dock-side-peek,
      .pet-happy-bounce,
      .twintail-sway,
      .twintail-walk,
      .pet-eye-blink,
      .leg-walk-left,
      .leg-walk-right,
      .leg-dangle-left,
      .leg-dangle-right,
      .leg-sit-left,
      .leg-sit-right,
      .arm-walk-left,
      .arm-walk-right,
      .arm-wave
    ) {
    animation: none;
  }
</style>
