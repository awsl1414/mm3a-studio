<script lang="ts">
interface Props {
  src?: string | null;
  name?: string | null;
  size?: number;
  ring?: boolean;
  class?: string;
}

let { src = null, name = 'MM3A', size = 40, ring = false, class: className = '' }: Props = $props();

// 仅允许经后端代理转码或本地内联生成的 data:image/ URL，禁止直接加载外部 http(s) 或相对路径（遵循 CSP img-src 与 SSRF/XSS 防线）。
const SAFE_INLINE_AVATAR_URL_PATTERN =
  /^data:image\/(?:(?:png|jpeg|jpg|webp|gif);base64,[A-Za-z0-9+/=\s]+|svg\+xml;(?:charset=utf-8|utf8|base64),.+)$/i;

function isSafeInlineAvatarUrl(value: string | null | undefined): value is string {
  if (typeof value !== 'string') return false;
  const trimmed = value.trim();
  if (!trimmed) return false;
  return SAFE_INLINE_AVATAR_URL_PATTERN.test(trimmed);
}

const uid = $props.id();

interface AvatarPalette {
  bgFrom: string;
  bgTo: string;
  halo: string;
  hairPrimary: string;
  hairShadow: string;
  accent: string;
  headphone: string;
  skin: string;
  cheek: string;
  collar: string;
}

// 4 套原创轻二次元「水月声学研究所」柔光配色，按用户名稳定哈希映射，明暗主题均具高辨识度
const PALETTES: readonly AvatarPalette[] = [
  {
    bgFrom: '#1b264f',
    bgTo: '#312e6b',
    halo: '#38bdf8',
    hairPrimary: '#dbeafe',
    hairShadow: '#93c5fd',
    accent: '#38bdf8',
    headphone: '#f8fafc',
    skin: '#fff1eb',
    cheek: '#fda4af',
    collar: '#1e293b',
  },
  {
    bgFrom: '#3b1d3a',
    bgTo: '#6b2756',
    halo: '#f472b6',
    hairPrimary: '#fce7f3',
    hairShadow: '#f9a8d4',
    accent: '#fb7185',
    headphone: '#fff7ed',
    skin: '#fff3ee',
    cheek: '#fb7185',
    collar: '#311a34',
  },
  {
    bgFrom: '#13313d',
    bgTo: '#1f4e5f',
    halo: '#2dd4bf',
    hairPrimary: '#e0f2fe',
    hairShadow: '#7dd3fc',
    accent: '#22d3ee',
    headphone: '#f0fdfa',
    skin: '#fff2ec',
    cheek: '#f9a8d4',
    collar: '#16303c',
  },
  {
    bgFrom: '#2c2246',
    bgTo: '#4c326e',
    halo: '#f59e0b',
    hairPrimary: '#fef3c7',
    hairShadow: '#fcd34d',
    accent: '#f59e0b',
    headphone: '#faf5ff',
    skin: '#fff3ec',
    cheek: '#fda4af',
    collar: '#2a1f42',
  },
];

let loadFailed = $state(false);

$effect(() => {
  void src;
  loadFailed = false;
});

let resolvedImageUrl = $derived.by(() => {
  if (loadFailed) return null;
  if (!isSafeInlineAvatarUrl(src)) return null;
  return src.trim();
});

let palette = $derived.by(() => {
  const seed = (name ?? 'MM3A').trim() || 'MM3A';
  let hash = 2166136261;
  for (let i = 0; i < seed.length; i++) {
    hash ^= seed.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return PALETTES[Math.abs(hash) % PALETTES.length];
});

function handleImgError(): void {
  loadFailed = true;
}
</script>

<div
  style={`width:${size}px;height:${size}px;`}
  class={`relative inline-flex shrink-0 items-center justify-center overflow-hidden rounded-[var(--studio-radius-inner)] bg-studio-elevated select-none ${
    ring
      ? 'ring-2 ring-accent-cyan/45 ring-offset-2 ring-offset-studio-panel shadow-sm'
      : 'border border-studio-border'
  } ${className}`.trim()}
>
  {#if resolvedImageUrl}
    <img
      src={resolvedImageUrl}
      alt={name ?? 'Avatar'}
      loading="lazy"
      decoding="async"
      onerror={handleImgError}
      class="h-full w-full object-cover"
    />
  {:else}
    <svg
      viewBox="0 0 96 96"
      class="h-full w-full"
      role="img"
      aria-label={name ?? 'Acoustic Lab Avatar'}
    >
      <defs>
        <linearGradient id={`${uid}-bg`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color={palette.bgFrom} />
          <stop offset="100%" stop-color={palette.bgTo} />
        </linearGradient>
        <radialGradient id={`${uid}-glow`} cx="50%" cy="38%" r="54%">
          <stop offset="0%" stop-color={palette.halo} stop-opacity="0.42" />
          <stop offset="70%" stop-color={palette.halo} stop-opacity="0.08" />
          <stop offset="100%" stop-color={palette.halo} stop-opacity="0" />
        </radialGradient>
        <linearGradient id={`${uid}-hair`} x1="0.2" y1="0" x2="0.8" y2="1">
          <stop offset="0%" stop-color={palette.hairPrimary} />
          <stop offset="100%" stop-color={palette.hairShadow} />
        </linearGradient>
      </defs>

      <!-- 背景与柔光晕 -->
      <rect width="96" height="96" fill={`url(#${uid}-bg)`} />
      <circle cx="48" cy="40" r="40" fill={`url(#${uid}-glow)`} />

      <!-- 声学星月背景装饰 -->
      <path
        d="M 16 24 A 7 7 0 1 1 23 31 A 5.2 5.2 0 1 0 16 24 Z"
        fill={palette.accent}
        opacity="0.72"
      />
      <circle cx="78" cy="21" r="1.8" fill={palette.hairPrimary} opacity="0.8" />
      <circle cx="83" cy="30" r="1.1" fill={palette.accent} opacity="0.75" />
      <path
        d="M 10 74 Q 24 68 38 74 T 66 74 T 90 70"
        fill="none"
        stroke={palette.accent}
        stroke-width="1.2"
        stroke-opacity="0.28"
      />

      <!-- 监听头梁 -->
      <path
        d="M 22 51 C 22 25 32 16 48 16 C 64 16 74 25 74 51"
        fill="none"
        stroke={palette.headphone}
        stroke-width="4.2"
        stroke-linecap="round"
      />
      <path
        d="M 24 49 C 24 27 33 19 48 19 C 63 19 72 27 72 49"
        fill="none"
        stroke={palette.accent}
        stroke-width="1.3"
        stroke-opacity="0.85"
      />

      <!-- 后发丝轮廓 -->
      <path
        d="M 25 46 C 23 64 21 78 24 94 L 72 94 C 75 78 73 64 71 46 C 70 30 61 23 48 23 C 35 23 26 30 25 46 Z"
        fill={palette.hairShadow}
      />

      <!-- 颈部与水月声学立领制服 -->
      <rect x="43" y="67" width="10" height="10" rx="4" fill={palette.skin} />
      <path
        d="M 26 96 C 28 80 35 74 48 74 C 61 74 68 80 70 96 Z"
        fill={palette.collar}
      />
      <path
        d="M 38 75 L 48 86 L 58 75"
        fill="none"
        stroke={palette.accent}
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <circle cx="48" cy="87" r="2.2" fill={palette.hairPrimary} />

      <!-- 脸部轮廓 -->
      <path
        d="M 31 44 C 31 32 38 27 48 27 C 58 27 65 32 65 44 C 65 57 57 69 48 70 C 39 69 31 57 31 44 Z"
        fill={palette.skin}
      />

      <!-- 腮红 -->
      <ellipse cx="37.5" cy="54.5" rx="3.4" ry="1.8" fill={palette.cheek} opacity="0.34" />
      <ellipse cx="58.5" cy="54.5" rx="3.4" ry="1.8" fill={palette.cheek} opacity="0.34" />

      <!-- 轻二次元明眸与微扬笑意 -->
      <g fill="#1e2438">
        <ellipse cx="40.5" cy="49.5" rx="2.7" ry="3.4" />
        <ellipse cx="55.5" cy="49.5" rx="2.7" ry="3.4" />
      </g>
      <circle cx="41.4" cy="48.3" r="1.15" fill="#ffffff" />
      <circle cx="56.4" cy="48.3" r="1.15" fill="#ffffff" />
      <circle cx="39.8" cy="51.1" r="0.65" fill={palette.accent} />
      <circle cx="54.8" cy="51.1" r="0.65" fill={palette.accent} />
      <path
        d="M 37.2 46.2 Q 40.5 44.6 43.4 46.4"
        fill="none"
        stroke="#272e47"
        stroke-width="1.3"
        stroke-linecap="round"
      />
      <path
        d="M 52.6 46.4 Q 55.5 44.6 58.8 46.2"
        fill="none"
        stroke="#272e47"
        stroke-width="1.3"
        stroke-linecap="round"
      />
      <path
        d="M 45.2 59.5 Q 48 61.6 50.8 59.5"
        fill="none"
        stroke="#9a6370"
        stroke-width="1.35"
        stroke-linecap="round"
      />

      <!-- 前刘海与鬓角发束 -->
      <path
        d="M 27 48 C 27 30 35 22 48 22 C 61 22 69 30 69 48 C 66 42 63 36 59 34 C 58 40 55 43 52 44 C 51 39 49 35 48 33 C 46 37 43 42 39 44 C 37 40 36 36 35 34 C 32 37 29 42 27 48 Z"
        fill={`url(#${uid}-hair)`}
      />
      <!-- 鬓角垂落丝 -->
      <path
        d="M 28 45 C 26 56 27 68 31 75 C 32 67 32 56 32 48 Z"
        fill={palette.hairPrimary}
        opacity="0.92"
      />
      <path
        d="M 68 45 C 70 56 69 68 65 75 C 64 67 64 56 64 48 Z"
        fill={palette.hairPrimary}
        opacity="0.92"
      />

      <!-- 监听耳机耳罩（带发光声学环） -->
      <rect x="19" y="45" width="9" height="17" rx="4.5" fill={palette.headphone} />
      <rect x="21.5" y="48.5" width="4" height="10" rx="2" fill={palette.accent} />
      <rect x="68" y="45" width="9" height="17" rx="4.5" fill={palette.headphone} />
      <rect x="70.5" y="48.5" width="4" height="10" rx="2" fill={palette.accent} />

      <!-- 侧边星芒发卡 -->
      <path
        d="M 60 32 L 62 29 L 64 32 L 67 33.5 L 64 35 L 62 38 L 60 35 L 57 33.5 Z"
        fill={palette.accent}
      />
    </svg>
  {/if}
</div>
