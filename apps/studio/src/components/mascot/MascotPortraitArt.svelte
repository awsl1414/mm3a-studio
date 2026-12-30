<script lang="ts">
import type { MascotExpression, MascotPersonaId, StudioThemeId } from '../../lib/types';
import {
  ANIME_PERSONA_PALETTES,
  clampGazeOffset,
  type MascotPose,
  THEME_AURA_PALETTES,
} from './mascot-art-palettes';
import { resolveMiaPortraitSprite } from './mia-sprites';

interface Props {
  persona: MascotPersonaId;
  expression: MascotExpression;
  pose: MascotPose;
  theme: StudioThemeId;
  ledColorHex: string;
  vuLevel: number;
  audioReactive: boolean;
  tapped: boolean;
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
  gazeX,
  gazeY,
  reducedMotion,
  ariaLabel,
}: Props = $props();

const uid = $props.id();

let p = $derived(ANIME_PERSONA_PALETTES[persona]);
let aura = $derived(THEME_AURA_PALETTES[theme]);
let clampedVu = $derived(audioReactive ? Math.max(0, Math.min(1, vuLevel)) : 0);
let activeLed = $derived(ledColorHex || p.defaultLedHex);
let gx = $derived(clampGazeOffset(gazeX, 2.0));
let gy = $derived(clampGazeOffset(gazeY, 1.4));

let isHappy = $derived(pose === 'happy_tap' || tapped);
let isShush = $derived(pose === 'mute_shush');
let isGuard = $derived(pose === 'guard_focus');
let isSleep = $derived(pose === 'sit_sleep');
let isGroove = $derived(
  pose === 'listen_groove' || (expression === 'listening' && clampedVu > 0.05),
);
let isOverdrive = $derived(aura.isOverdrive || expression === 'secret_overdrive');
let showBlush = $derived(isHappy || isGroove || pose === 'wave_bye' || persona === 'haru');
let ledGlowOpacity = $derived(isOverdrive ? 0.95 : isGuard ? 0.85 : 0.45 + clampedVu * 0.5);
let isMiaSprite = $derived(persona === 'mia');
let miaPortraitSrc = $derived(resolveMiaPortraitSprite(pose, expression, tapped));
let spriteParallaxTransform = $derived(
  reducedMotion
    ? 'translate3d(0, 0, 0)'
    : `translate3d(${(gx * 0.7).toFixed(2)}px, ${(gy * 0.55).toFixed(2)}px, 0)`,
);
</script>

{#if isMiaSprite}
  <!-- 原创商业级日系赛璐璐透明 WebP 侧栏半身立绘（2.5D 呼吸 + 实时 LED 耳机晕染 + 微星光玻璃背衬） -->
  <div
    class="mia-portrait-shell relative h-full w-full overflow-hidden rounded-[18px] select-none"
    style={`background: radial-gradient(circle at 50% 34%, ${aura.backdropFrom}, ${aura.backdropTo} 72%, transparent 100%); box-shadow: inset 0 0 0 1px ${isOverdrive ? aura.ringSecondary : activeLed}4d, 0 4px 14px -6px ${activeLed}36;`}
    data-mascot-renderer="webp"
  >
    <!-- 实时音频耳机光环晕染（严格绑定当前输入源 LED 色值与 VU 电平） -->
    <div
      aria-hidden="true"
      class="pointer-events-none absolute inset-0 transition-opacity duration-200"
      style={`background: radial-gradient(circle at 50% 42%, ${activeLed}44 0%, ${aura.ringPrimary}1c 46%, transparent 74%); opacity: ${Math.min(1, 0.38 + clampedVu * 0.62)};`}
    ></div>

    <!-- 声学星轨细弧与音频电平光晕背景层 -->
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
        stroke-opacity={isOverdrive ? '0.45' : 0.16 + clampedVu * 0.28}
        stroke-width={isOverdrive ? '1.2' : '0.85'}
        stroke-dasharray="5 4"
      />
      <path
        d="M14 142 Q54 124 90 134 T166 126"
        fill="none"
        stroke={activeLed}
        stroke-opacity={0.2 + clampedVu * 0.35}
        stroke-width="1.1"
      />
    </svg>

    <!-- 2.5D 轻呼吸 / 听歌律动 / 轻触弹跳立绘精灵层 -->
    <div
      class={[
        'mia-portrait-stage relative z-10 h-full w-full',
        !reducedMotion && isGroove && 'portrait-groove',
        !reducedMotion && !isGroove && 'portrait-breathe',
        !reducedMotion && tapped && 'portrait-pop',
      ]}
    >
      <img
        src={miaPortraitSrc}
        alt={ariaLabel}
        draggable="false"
        decoding="async"
        class="pointer-events-none h-full w-full object-contain object-bottom will-change-transform"
        style={`transform: ${spriteParallaxTransform} scale(1.06); filter: drop-shadow(0 3px 8px rgba(8, 13, 28, 0.32)) drop-shadow(0 0 ${Math.round(4 + clampedVu * 8)}px ${activeLed}38);`}
      />
    </div>

    <!-- 极细顶部玻璃高光边与情境微星光粒子 -->
    <div
      aria-hidden="true"
      class="pointer-events-none absolute inset-0 z-20 rounded-[inherit]"
      style="box-shadow: inset 0 1px 0 0 rgba(255, 255, 255, 0.26);"
    ></div>

    {#if isHappy || isGroove || isOverdrive || isSleep}
      <svg
        viewBox="0 0 180 180"
        class="pointer-events-none absolute inset-0 z-20 h-full w-full"
        aria-hidden="true"
      >
        {#if isHappy}
          <polygon
            points="28,28 30,33.5 35.5,35.5 30,37.5 28,43 26,37.5 20.5,35.5 26,33.5"
            fill={aura.sparkle}
            class={[!reducedMotion && 'mia-sparkle-twinkle']}
          />
          <path
            d="M148 28 C148 25 152 24 154 27 C156 24 160 25 160 28 C160 32 154 36 154 36 C154 36 148 32 148 28 Z"
            fill={p.blush}
            opacity="0.92"
          />
        {:else if isGroove || isOverdrive}
          <g fill={activeLed} opacity="0.92" class={[!reducedMotion && 'mia-sparkle-twinkle']}>
            <path
              d="M148 42 V26 L160 23 V37"
              fill="none"
              stroke={activeLed}
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
            <ellipse cx="145.5" cy="42.5" rx="3.4" ry="2.4" />
            <ellipse cx="157.5" cy="37.5" rx="3.4" ry="2.4" />
          </g>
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
  </div>
{:else}
<!-- 6–7 头身日系赛璐璐胸上半身立绘（柔和细色线 0.6–0.85px，通透浮雕视窗，非圆形裁切） -->
<svg
  viewBox="0 0 180 180"
  class="h-full w-full overflow-visible"
  role="img"
  aria-label={ariaLabel}
>
  <defs>
    <clipPath id={`${uid}-frame`}>
      <rect x="4" y="4" width="172" height="172" rx="26" />
    </clipPath>

    <radialGradient id={`${uid}-bg-glow`} cx="50%" cy="38%" r="64%">
      <stop offset="0%" stop-color={aura.backdropFrom} />
      <stop offset="68%" stop-color={aura.backdropTo} />
      <stop offset="100%" stop-color="rgba(15, 23, 42, 0)" />
    </radialGradient>

    <linearGradient id={`${uid}-hair`} x1="18%" y1="4%" x2="82%" y2="100%">
      <stop offset="0%" stop-color={p.hairTop} />
      <stop offset="52%" stop-color={p.hairMid} />
      <stop offset="100%" stop-color={p.hairTip} />
    </linearGradient>

    <linearGradient id={`${uid}-hair-back`} x1="50%" y1="0%" x2="50%" y2="100%">
      <stop offset="0%" stop-color={p.hairMid} />
      <stop offset="65%" stop-color={p.hairTip} />
      <stop offset="100%" stop-color={p.hairShadow} />
    </linearGradient>

    <linearGradient id={`${uid}-skin`} x1="40%" y1="0%" x2="60%" y2="100%">
      <stop offset="0%" stop-color={p.skinLight} />
      <stop offset="72%" stop-color={p.skinBase} />
      <stop offset="100%" stop-color={p.skinShadow} />
    </linearGradient>

    <linearGradient id={`${uid}-iris`} x1="50%" y1="0%" x2="50%" y2="100%">
      <stop offset="0%" stop-color={p.eyeUpper} />
      <stop offset="56%" stop-color={p.eyeMid} />
      <stop offset="100%" stop-color={p.eyeLower} />
    </linearGradient>

    <linearGradient id={`${uid}-jacket`} x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color={p.jacketMain} />
      <stop offset="100%" stop-color={p.jacketShadow} />
    </linearGradient>

    <linearGradient id={`${uid}-hp`} x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color={p.hpShellLight} />
      <stop offset="100%" stop-color={p.hpShellShade} />
    </linearGradient>

    <radialGradient id={`${uid}-blush`} cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color={p.blush} stop-opacity="0.52" />
      <stop offset="100%" stop-color={p.blush} stop-opacity="0" />
    </radialGradient>

    <linearGradient id={`${uid}-overdrive-ring`} x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color={aura.ringPrimary} />
      <stop offset="55%" stop-color={activeLed} />
      <stop offset="100%" stop-color={aura.ringSecondary} />
    </linearGradient>
  </defs>

  <!-- 柔和半身浮雕玻璃底框（取消死板圆形硬裁切） -->
  <rect
    x="4"
    y="4"
    width="172"
    height="172"
    rx="26"
    fill={`url(#${uid}-bg-glow)`}
    stroke={`url(#${uid}-overdrive-ring)`}
    stroke-opacity={isOverdrive ? '0.85' : '0.42'}
    stroke-width={isOverdrive ? '1.35' : '0.9'}
  />

  <!-- 背景精密声学星轨细弧 -->
  <g clip-path={`url(#${uid}-frame)`}>
    <circle
      cx="90"
      cy="84"
      r="66"
      fill="none"
      stroke={aura.ringPrimary}
      stroke-opacity={isOverdrive ? '0.35' : '0.16'}
      stroke-width="0.7"
      stroke-dasharray="5 4"
    />
    <path
      d="M16 140 Q52 122 90 132 T164 126"
      fill="none"
      stroke={activeLed}
      stroke-opacity={0.18 + clampedVu * 0.25}
      stroke-width="0.9"
    />

    <!-- 主体呼吸与律动组 -->
    <g
      class={[
        'portrait-body',
        !reducedMotion && isGroove && 'portrait-groove',
        !reducedMotion && !isGroove && 'portrait-breathe',
        !reducedMotion && tapped && 'portrait-pop',
      ]}
    >
      <!-- 后发与双马尾层 -->
      <g class={[!reducedMotion && 'hair-sway']}>
        {#if persona === 'mia'}
          <!-- 左侧银白→冰蓝飘逸多束双马尾 -->
          <path
            d="M44 68 C22 76 12 106 16 140 C19 156 27 168 35 176 C33 158 34 140 40 124 C36 142 39 159 47 174 C51 154 52 132 54 108 Z"
            fill={`url(#${uid}-hair-back)`}
            stroke={p.line}
            stroke-width="0.75"
            stroke-linejoin="round"
          />
          <path
            d="M40 78 C26 90 21 116 25 144 C29 124 35 104 45 92 Z"
            fill={p.hairRim}
            opacity="0.34"
          />
          <!-- 右侧银白→冰蓝飘逸多束双马尾 -->
          <path
            d="M136 68 C158 76 168 106 164 140 C161 156 153 168 145 176 C147 158 146 140 140 124 C144 142 141 159 133 174 C129 154 128 132 126 108 Z"
            fill={`url(#${uid}-hair-back)`}
            stroke={p.line}
            stroke-width="0.75"
            stroke-linejoin="round"
          />
          <path
            d="M140 78 C154 90 159 116 155 144 C151 124 145 104 135 92 Z"
            fill={p.hairRim}
            opacity="0.34"
          />
          <!-- 双马尾星形蝴蝶结发饰 -->
          <path
            d="M44 65 L32 58 L35 72 Z M44 65 L31 74 L41 79 Z"
            fill={p.ribbon}
            stroke={p.line}
            stroke-width="0.6"
          />
          <path
            d="M136 65 L148 58 L145 72 Z M136 65 L149 74 L139 79 Z"
            fill={p.ribbon}
            stroke={p.line}
            stroke-width="0.6"
          />
        {:else if persona === 'haru'}
          <!-- 樱羽波波头层次后发 -->
          <path
            d="M43 66 C30 84 28 118 39 144 C49 148 58 142 62 134 L118 134 C122 142 131 148 141 144 C152 118 150 84 137 66 Z"
            fill={`url(#${uid}-hair-back)`}
            stroke={p.line}
            stroke-width="0.75"
          />
        {:else}
          <!-- 夜航星紫垂顺长发 -->
          <path
            d="M42 64 C28 92 26 140 34 176 L146 176 C154 140 152 92 138 64 Z"
            fill={`url(#${uid}-hair-back)`}
            stroke={p.line}
            stroke-width="0.75"
          />
        {/if}

        <!-- 颈后衬发底影 -->
        <path
          d="M52 88 C52 118 58 144 90 146 C122 144 128 118 128 88 Z"
          fill={p.hairShadow}
          opacity="0.58"
        />
      </g>

      <!-- 流线型头戴耳机后头梁 -->
      <path
        d="M36 82 C36 32 60 15 90 15 C120 15 144 32 144 82"
        fill="none"
        stroke={`url(#${uid}-hp)`}
        stroke-width="6.5"
        stroke-linecap="round"
      />
      <path
        d="M36 82 C36 32 60 15 90 15 C120 15 144 32 144 82"
        fill="none"
        stroke={p.line}
        stroke-width="0.75"
      />
      <path
        d="M66 17.5 C78 14.5 102 14.5 114 17.5"
        fill="none"
        stroke={activeLed}
        stroke-width="1.8"
        stroke-linecap="round"
        opacity={ledGlowOpacity}
      />

      {#if persona === 'luna'}
        <!-- 露娜声学猫耳微饰 -->
        <path
          d="M48 34 L54 13 L69 24 Z"
          fill={p.jacketMain}
          stroke={p.line}
          stroke-width="0.75"
        />
        <path d="M53 30 L56 19 L65 25 Z" fill={activeLed} opacity="0.65" />
        <path
          d="M132 34 L126 13 L111 24 Z"
          fill={p.jacketMain}
          stroke={p.line}
          stroke-width="0.75"
        />
        <path d="M127 30 L124 19 L115 25 Z" fill={activeLed} opacity="0.65" />
      {/if}

      <!-- 纤细颈部、锁骨与声学研究所水手领短外套 -->
      <path
        d="M80 118 L80 137 C80 142 100 142 100 137 L100 118 Z"
        fill={`url(#${uid}-skin)`}
        stroke={p.line}
        stroke-width="0.65"
      />
      <!-- 颈部柔和投影 -->
      <path d="M80 120 Q90 130 100 120 L100 128 Q90 135 80 128 Z" fill={p.skinShadow} opacity="0.65" />

      <!-- 精致锁骨与前胸底衬 -->
      <path
        d="M54 146 C62 135 74 133 80 133 L100 133 C106 133 118 135 126 146 L136 178 L44 178 Z"
        fill={p.collarBase}
        stroke={p.line}
        stroke-width="0.7"
      />
      <path
        d="M78 138 Q84 141 88 140 M102 138 Q96 141 92 140"
        fill="none"
        stroke={p.skinShadow}
        stroke-width="0.65"
        stroke-linecap="round"
      />

      <!-- 短外套主体（修身肩线与轻盈下摆） -->
      <path
        d="M46 178 C47 154 53 141 68 136 L90 156 L112 136 C127 141 133 154 134 178 Z"
        fill={`url(#${uid}-jacket)`}
        stroke={p.line}
        stroke-width="0.8"
        stroke-linejoin="round"
      />
      <!-- 轻盈水手领（双层领边线） -->
      <path
        d="M66 135 L90 158 L114 135 L125 141 L115 162 L90 158 L65 162 L55 141 Z"
        fill={p.collarBase}
        stroke={p.line}
        stroke-width="0.7"
        stroke-linejoin="round"
      />
      <path
        d="M60 143 L67 157 L87 155 M120 143 L113 157 L93 155"
        fill="none"
        stroke={p.collarStripe}
        stroke-width="1.25"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <!-- 领结丝带与暖琥珀 VDSF 声学棱晶胸针 -->
      <path
        d="M90 156 L77 171 L84 174 L90 161 L96 174 L103 171 Z"
        fill={p.ribbon}
        stroke={p.line}
        stroke-width="0.6"
        stroke-linejoin="round"
      />
      <polygon
        points="90,151 95.5,156.5 90,162 84.5,156.5"
        fill={p.broochGold}
        stroke={p.line}
        stroke-width="0.6"
      />
      <polygon points="90,153.2 92.8,156.5 90,159.5 87.2,156.5" fill={p.broochGlow} opacity="0.85" />

      <!-- 耳廓精细线条 -->
      <path
        d="M52 86 C47 86 46 97 52 101"
        fill={p.skinBase}
        stroke={p.line}
        stroke-width="0.65"
      />
      <path
        d="M128 86 C133 86 134 97 128 101"
        fill={p.skinBase}
        stroke={p.line}
        stroke-width="0.65"
      />

      <!-- 精致日系尖下巴瓜子脸轮廓（彻底告别土豆圆头） -->
      <path
        d="M53 68 C52 87 55 104 67 115 C75 122 84 126.5 90 127 C96 126.5 105 122 113 115 C125 104 128 87 127 68 C126 46 112 34 90 34 C68 34 54 46 53 68 Z"
        fill={`url(#${uid}-skin)`}
        stroke={p.line}
        stroke-width="0.72"
      />

      <!-- 腮红柔光渐变 -->
      <ellipse
        cx="67"
        cy="101"
        rx="9.5"
        ry="5.2"
        fill={`url(#${uid}-blush)`}
        opacity={showBlush ? '0.92' : '0.52'}
      />
      <ellipse
        cx="113"
        cy="101"
        rx="9.5"
        ry="5.2"
        fill={`url(#${uid}-blush)`}
        opacity={showBlush ? '0.92' : '0.52'}
      />
      {#if isHappy}
        <path
          d="M62 102 L65 99.5 M66.5 102.5 L69.5 100 M111 102 L114 99.5 M115.5 102.5 L118.5 100"
          stroke={p.blush}
          stroke-width="0.7"
          stroke-linecap="round"
          opacity="0.7"
        />
      {/if}

      <!-- 多层通透宝石星眸（左眼 + 右眼） -->
      <g class={[!reducedMotion && !isSleep && !isHappy && 'eye-blink']}>
        {#if isHappy}
          <!-- 开心微笑弯月眼 -->
          <path
            d="M62 91 Q71 81 80 90.5"
            fill="none"
            stroke={p.eyeLash}
            stroke-width="2.1"
            stroke-linecap="round"
          />
          <path
            d="M100 90.5 Q109 81 118 91"
            fill="none"
            stroke={p.eyeLash}
            stroke-width="2.1"
            stroke-linecap="round"
          />
          <path
            d="M63 85 Q71 80 79 84 M101 84 Q109 80 117 85"
            fill="none"
            stroke={p.lineSoft}
            stroke-width="0.6"
            stroke-linecap="round"
          />
        {:else if isSleep}
          <!-- 深夜微眠安详闭眼 -->
          <path
            d="M62 91 Q71 96.5 80 91"
            fill="none"
            stroke={p.eyeLash}
            stroke-width="1.65"
            stroke-linecap="round"
          />
          <path
            d="M100 91 Q109 96.5 118 91"
            fill="none"
            stroke={p.eyeLash}
            stroke-width="1.65"
            stroke-linecap="round"
          />
          <path
            d="M63 93.5 L60.5 95 M79 93.5 L81.5 95 M101 93.5 L98.5 95 M117 93.5 L119.5 95"
            stroke={p.eyeLash}
            stroke-width="0.7"
            stroke-linecap="round"
          />
        {:else}
          <!-- 左眼 -->
          <g>
            <!-- 双眼皮细折痕 -->
            <path
              d="M62 80.5 Q71 76.5 79.5 80"
              fill="none"
              stroke={p.lineSoft}
              stroke-width="0.55"
              stroke-linecap="round"
            />
            <!-- 眼白与顶部微影 -->
            <path
              d="M61.5 88.5 C63.5 81.5 75.5 81.5 79.5 88.2 C78.5 95.5 64 96.2 61.5 88.5 Z"
              fill="#ffffff"
            />
            <path
              d="M62 87 C64.5 82.5 75 82.5 79 87 L78 89.2 C74 86.2 66 86.2 62.5 89 Z"
              fill="#dce4f8"
              opacity="0.7"
            />
            <!-- 虹膜与瞳孔（随指针微追视） -->
            <g transform={`translate(${gx}, ${gy})`}>
              <ellipse cx="71.2" cy="89.4" rx="6.3" ry="7.4" fill={`url(#${uid}-iris)`} />
              <ellipse cx="71.2" cy="89.2" rx="3.1" ry="3.8" fill={p.eyePupil} />
              <!-- 底部月牙通透反光弧 -->
              <path
                d="M66.8 92.6 Q71.2 96.6 75.6 92.6 Q71.2 94.3 66.8 92.6 Z"
                fill={p.eyeCrescent}
                opacity="0.92"
              />
              <!-- 双星高光 -->
              <polygon
                points="68.3,83.8 69.1,85.4 70.7,86.1 69.1,86.8 68.3,88.4 67.5,86.8 65.9,86.1 67.5,85.4"
                fill="#ffffff"
              />
              <circle cx="74.4" cy="91.8" r="1.15" fill="#ffffff" opacity="0.92" />
            </g>
            <!-- 纤长精致上睫毛（弧度尖细收尾） -->
            <path
              d="M59.2 88.2 C62.5 80.5 75.2 79.8 80.6 87.2 C76.2 82.8 64.8 83 60.8 89.2 Z"
              fill={p.eyeLash}
            />
            <path
              d="M60.2 87.2 L58 84.8 M63 83.2 L61.5 81"
              stroke={p.eyeLash}
              stroke-width="0.7"
              stroke-linecap="round"
            />
            <!-- 柔和下睫毛 -->
            <path
              d="M65.5 95.8 Q71.2 97.4 76.5 95.5"
              fill="none"
              stroke={p.lineSoft}
              stroke-width="0.6"
              stroke-linecap="round"
            />
          </g>

          <!-- 右眼 -->
          <g>
            <path
              d="M100.5 80 Q109 76.5 118 80.5"
              fill="none"
              stroke={p.lineSoft}
              stroke-width="0.55"
              stroke-linecap="round"
            />
            <path
              d="M100.5 88.2 C104.5 81.5 116.5 81.5 118.5 88.5 C116 96.2 101.5 95.5 100.5 88.2 Z"
              fill="#ffffff"
            />
            <path
              d="M101 87 C105 82.5 115.5 82.5 118 87 L117.5 89 C114 86.2 106 86.2 102 89.2 Z"
              fill="#dce4f8"
              opacity="0.7"
            />
            <g transform={`translate(${gx}, ${gy})`}>
              <ellipse cx="108.8" cy="89.4" rx="6.3" ry="7.4" fill={`url(#${uid}-iris)`} />
              <ellipse cx="108.8" cy="89.2" rx="3.1" ry="3.8" fill={p.eyePupil} />
              <path
                d="M104.4 92.6 Q108.8 96.6 113.2 92.6 Q108.8 94.3 104.4 92.6 Z"
                fill={p.eyeCrescent}
                opacity="0.92"
              />
              <polygon
                points="106.2,83.8 107.0,85.4 108.6,86.1 107.0,86.8 106.2,88.4 105.4,86.8 103.8,86.1 105.4,85.4"
                fill="#ffffff"
              />
              <circle cx="112.2" cy="91.8" r="1.15" fill="#ffffff" opacity="0.92" />
            </g>
            <path
              d="M120.8 88.2 C117.5 80.5 104.8 79.8 99.4 87.2 C103.8 82.8 115.2 83 119.2 89.2 Z"
              fill={p.eyeLash}
            />
            <path
              d="M119.8 87.2 L122 84.8 M117 83.2 L118.5 81"
              stroke={p.eyeLash}
              stroke-width="0.7"
              stroke-linecap="round"
            />
            <path
              d="M103.5 95.5 Q108.8 97.4 114.5 95.8"
              fill="none"
              stroke={p.lineSoft}
              stroke-width="0.6"
              stroke-linecap="round"
            />
          </g>
        {/if}
      </g>

      <!-- 极细鼻影点与柔和唇线 -->
      <path d="M90 99.5 L89.4 101.8" stroke={p.skinShadow} stroke-width="0.75" stroke-linecap="round" />
      {#if isHappy}
        <path
          d="M84.5 110.2 Q90 116.2 95.5 110.2 Q90 112 84.5 110.2 Z"
          fill={p.lip}
          stroke={p.line}
          stroke-width="0.55"
        />
      {:else if isShush}
        <circle cx="90" cy="111.5" r="2.1" fill={p.lip} opacity="0.85" />
      {:else if isGuard}
        <path
          d="M86 112 Q90 110.5 94 112"
          fill="none"
          stroke={p.line}
          stroke-width="0.9"
          stroke-linecap="round"
        />
      {:else if isSleep}
        <path
          d="M87 111.5 Q90 113 93 111.5"
          fill="none"
          stroke={p.lineSoft}
          stroke-width="0.8"
          stroke-linecap="round"
        />
      {:else}
        <path
          d="M85.2 110.8 Q90 114.3 94.8 110.8"
          fill="none"
          stroke={p.lip}
          stroke-width="1.05"
          stroke-linecap="round"
        />
      {/if}

      <!-- 多束层次飘逸前发、侧鬓与天使光环发丝高光 -->
      <g>
        <!-- 主发冠 -->
        <path
          d="M46 84 C43 52 58 26 90 25 C122 26 137 52 134 84 C131 66 123 50 116 44 C118 57 115 69 109 78 C108 64 103 52 96 47 C96 62 92 73 86 80 C84 65 81 54 75 48 C72 62 67 72 60 79 C59 64 56 54 53 49 C50 61 48 73 46 84 Z"
          fill={`url(#${uid}-hair)`}
          stroke={p.line}
          stroke-width="0.72"
          stroke-linejoin="round"
        />
        <!-- 精细修容侧鬓（垂落至肩前） -->
        <path
          d="M49 74 C44 96 46 122 57 139 C58 122 58 102 56 86 Z"
          fill={`url(#${uid}-hair)`}
          stroke={p.line}
          stroke-width="0.68"
          stroke-linejoin="round"
        />
        <path
          d="M131 74 C136 96 134 122 123 139 C122 122 122 102 124 86 Z"
          fill={`url(#${uid}-hair)`}
          stroke={p.line}
          stroke-width="0.68"
          stroke-linejoin="round"
        />
        <!-- 眉上细碎透光刘海 -->
        <path
          d="M66 44 C64 58 61 69 57 78 C64 71 69 61 72 48 Z M82 42 C82 56 80 68 78 78 C84 69 88 58 89 44 Z M102 44 C103 58 106 69 111 78 C110 66 109 55 107 45 Z"
          fill={p.hairMid}
          opacity="0.55"
        />
        <!-- 天使光环发丝高光带 -->
        <path
          d="M59 54 Q70 46 81 51 L78 55 Q70 51 62 57 Z M94 49 Q107 46 120 55 L117 58 Q106 51 96 53 Z"
          fill={p.hairHighlight}
          opacity="0.82"
        />
        <!-- 灵动呆毛 -->
        <path
          d="M90 26 C87 17 95 10 103 14 C97 15 94 19 94 26 Z"
          fill={p.hairTop}
          stroke={p.line}
          stroke-width="0.6"
        />
        <!-- 细腻眉毛（透出刘海微光） -->
        <path
          d={isGuard ? 'M64 74 L77 77.5 M116 74 L103 77.5' : 'M64 75.5 Q71 73 78 75 M102 75 Q109 73 116 75.5'}
          fill="none"
          stroke={p.line}
          stroke-width="0.85"
          stroke-linecap="round"
        />
      </g>

      <!-- 流线型银白监听耳罩（实时绑定输入源 LED 色值！） -->
      <g>
        <!-- 左耳罩 -->
        <rect
          x="30"
          y="74"
          width="17"
          height="36"
          rx="8.5"
          fill={`url(#${uid}-hp)`}
          stroke={p.line}
          stroke-width="0.75"
        />
        <rect x="42" y="78" width="5.5" height="28" rx="2.7" fill={p.hpCushion} />
        <rect
          x="33.5"
          y="80"
          width="6.5"
          height="24"
          rx="3.2"
          fill="none"
          stroke={activeLed}
          stroke-width="1.9"
          opacity={ledGlowOpacity}
        />
        <ellipse
          cx="36.8"
          cy="92"
          rx="6.5"
          ry="13"
          fill={activeLed}
          opacity={0.14 + clampedVu * 0.24}
        />

        <!-- 右耳罩 -->
        <rect
          x="133"
          y="74"
          width="17"
          height="36"
          rx="8.5"
          fill={`url(#${uid}-hp)`}
          stroke={p.line}
          stroke-width="0.75"
        />
        <rect x="132.5" y="78" width="5.5" height="28" rx="2.7" fill={p.hpCushion} />
        <rect
          x="140"
          y="80"
          width="6.5"
          height="24"
          rx="3.2"
          fill="none"
          stroke={activeLed}
          stroke-width="1.9"
          opacity={ledGlowOpacity}
        />
        <ellipse
          cx="143.2"
          cy="92"
          rx="6.5"
          ry="13"
          fill={activeLed}
          opacity={0.14 + clampedVu * 0.24}
        />
      </g>

      <!-- 姿态专属前景手势与点缀 -->
      {#if isShush}
        <!-- 食指轻抵唇边「嘘」手势 -->
        <path
          d="M87.5 112 C87.5 109.5 92.5 109.5 92.5 112 L93 128 C93 132 87 132 87 128 Z"
          fill={p.skinLight}
          stroke={p.line}
          stroke-width="0.68"
        />
        <path
          d="M82 128 C82 122 97 122 98 130 C98 138 82 138 82 128 Z"
          fill={p.skinBase}
          stroke={p.line}
          stroke-width="0.68"
        />
      {:else if isGroove}
        <!-- 单手轻扶右耳罩沉浸打拍子 -->
        <path
          d="M144 102 C151 104 152 117 146 125 L136 144 L126 140 L135 120 C138 112 139 101 144 102 Z"
          fill={p.skinBase}
          stroke={p.line}
          stroke-width="0.68"
        />
      {:else if isGuard}
        <!-- 轻护耳罩提醒手势 -->
        <path
          d="M32 103 C26 105 26 116 33 123 L42 136 L50 131 L41 116 Z"
          fill={p.skinBase}
          stroke={p.line}
          stroke-width="0.68"
        />
        <path
          d="M148 103 C154 105 154 116 147 123 L138 136 L130 131 L139 116 Z"
          fill={p.skinBase}
          stroke={p.line}
          stroke-width="0.68"
        />
      {/if}

      <!-- 灵动星光 / 音符微粒子 -->
      {#if isHappy}
        <path
          d="M146 42 C146 39 150 38 152 41 C154 38 158 39 158 42 C158 46 152 50 152 50 C152 50 146 46 146 42 Z"
          fill={p.blush}
          opacity="0.92"
        />
        <polygon
          points="32,36 33.4,39.6 37,41 33.4,42.4 32,46 30.6,42.4 27,41 30.6,39.6"
          fill={aura.sparkle}
        />
      {:else if isGroove || isOverdrive}
        <g fill={activeLed} opacity="0.88">
          <path d="M150 48 V34 L160 31 V43" fill="none" stroke={activeLed} stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
          <ellipse cx="148" cy="48.5" rx="3" ry="2.2" />
          <ellipse cx="158" cy="43.5" rx="3" ry="2.2" />
        </g>
      {:else if isSleep}
        <path
          d="M147 34 A7 7 0 1 0 156 43 A5.3 5.3 0 1 1 147 34 Z"
          fill={p.broochGlow}
          opacity="0.88"
        />
      {/if}
    </g>
  </g>
</svg>
{/if}

<style>
  .mia-portrait-stage {
    transform-origin: 50% 94%;
  }

  .mia-sparkle-twinkle {
    transform-origin: center;
    animation: mia-sparkle-pulse 2.2s ease-in-out infinite;
  }

  .portrait-body {
    transform-origin: 90px 168px;
  }

  .portrait-breathe {
    animation: mia-portrait-breathe 3.6s ease-in-out infinite;
  }

  .portrait-groove {
    animation: mia-portrait-groove 0.9s ease-in-out infinite;
  }

  .portrait-pop {
    animation: mia-portrait-pop 0.36s cubic-bezier(0.22, 1.35, 0.36, 1);
  }

  .hair-sway {
    transform-origin: 90px 56px;
    animation: mia-hair-sway 4.4s ease-in-out infinite;
  }

  .eye-blink {
    transform-origin: 90px 89px;
    animation: mia-blink 5.2s ease-in-out infinite;
  }

  @keyframes mia-portrait-breathe {
    0%,
    100% {
      transform: translateY(0px) scaleY(1);
    }
    50% {
      transform: translateY(-1.5px) scaleY(1.008);
    }
  }

  @keyframes mia-portrait-groove {
    0%,
    100% {
      transform: translateY(0px) rotate(-1.2deg);
    }
    50% {
      transform: translateY(-2.4px) rotate(1.4deg);
    }
  }

  @keyframes mia-portrait-pop {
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

  @keyframes mia-hair-sway {
    0%,
    100% {
      transform: rotate(-0.8deg);
    }
    50% {
      transform: rotate(0.9deg);
    }
  }

  @keyframes mia-blink {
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

  @keyframes mia-sparkle-pulse {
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

  :global(:root[data-motion-style='minimal']) .mia-sparkle-twinkle,
  :global(:root[data-motion-style='minimal']) .portrait-breathe,
  :global(:root[data-motion-style='minimal']) .portrait-groove,
  :global(:root[data-motion-style='minimal']) .portrait-pop,
  :global(:root[data-motion-style='minimal']) .hair-sway,
  :global(:root[data-motion-style='minimal']) .eye-blink {
    animation: none;
  }
</style>
