<script lang="ts">
import { ArrowUpRight, Bot, Cpu, Gauge, Radio, Sparkles } from '@lucide/svelte';
import { FLAGSHIP_MASCOTS, HARDWARE_INPUTS, MOONDROP_HUB_URL, pickText } from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import CapabilitiesPeqCard from './CapabilitiesPeqCard.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';

let activeInputId = $state<'bt' | 'usb' | 'aux' | 'opt' | 'coax'>('usb');
let activeMascotId = $state<'mia' | 'haru' | 'luna'>('mia');
let mascotHappy = $state(false);
let mascotPulseKey = $state(0);

let isZh = $derived(siteState.locale === 'zh-CN');
let isDark = $derived(siteState.resolvedScheme === 'dark');

let activeInput = $derived(
  HARDWARE_INPUTS.find((item) => item.id === activeInputId) ?? HARDWARE_INPUTS[1],
);
let activeMascot = $derived(
  FLAGSHIP_MASCOTS.find((item) => item.id === activeMascotId) ?? FLAGSHIP_MASCOTS[0],
);

let activeLedAura = $derived(
  activeInput.id === 'usb' ? (isDark ? '#cbd5e1' : '#94a3b8') : activeInput.ledColor,
);

let inputOptions = $derived<readonly SpringSegmentOption<'bt' | 'usb' | 'aux' | 'opt' | 'coax'>[]>(
  HARDWARE_INPUTS.map((item) => ({
    value: item.id,
    label: pickText(item.name, siteState.locale),
  })),
);

let mascotOptions = $derived<readonly SpringSegmentOption<'mia' | 'haru' | 'luna'>[]>(
  FLAGSHIP_MASCOTS.map((m) => ({
    value: m.id,
    label: pickText(m.shortName, siteState.locale),
  })),
);

const MASCOT_HALO: Record<'mia' | 'haru' | 'luna', { light: string; dark: string }> = {
  mia: { light: '#0062d1', dark: '#f0a83a' },
  haru: { light: '#e11d48', dark: '#fb7185' },
  luna: { light: '#4f46e5', dark: '#58beff' },
};

let activeMascotHalo = $derived(
  isDark ? MASCOT_HALO[activeMascotId].dark : MASCOT_HALO[activeMascotId].light,
);

function selectMascot(id: 'mia' | 'haru' | 'luna') {
  if (activeMascotId === id) {
    mascotHappy = !mascotHappy;
  } else {
    activeMascotId = id;
    mascotHappy = false;
  }
  mascotPulseKey += 1;
}

function getInputMeta(id: 'bt' | 'usb' | 'aux' | 'opt' | 'coax') {
  return HARDWARE_INPUTS.find((h) => h.id === id) ?? HARDWARE_INPUTS[0];
}

function getLedDotShadow(meta: (typeof HARDWARE_INPUTS)[number], active: boolean): string {
  if (meta.ledRingLight) {
    if (isDark) {
      return active
        ? '0 0 10px rgba(248, 250, 252, 0.72)'
        : 'inset 0 0 0 1px rgba(255, 255, 255, 0.24)';
    }
    return active
      ? 'inset 0 0 0 1px rgba(16, 19, 26, 0.22), 0 0 8px rgba(148, 163, 184, 0.48)'
      : 'inset 0 0 0 1px rgba(16, 19, 26, 0.22)';
  }
  return active ? `0 0 10px ${meta.ledColor}` : 'none';
}

function toggleMascotMood() {
  mascotHappy = !mascotHappy;
  mascotPulseKey += 1;
}
</script>

<section id="capabilities" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-20 sm:py-28">
  <div class="mx-auto max-w-[1160px] px-4 sm:px-6 lg:px-8">
    <!-- 极简标题区：1 主标题 + 1 句 ≤ 22 字副标题 -->
    <div {@attach scrollReveal({ delayMs: 0 })}>
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.25rem]">
        {isZh ? '每天都会用到的核心体验' : 'Built for everyday listening'}
      </h2>
      <p class="mt-2.5 text-base text-[var(--ink-secondary)]">
        {isZh ? '高频切源与专业调音一步到位，安静不打扰。' : 'Fast daily controls in a calm workspace.'}
      </p>
    </div>

    <!-- 第一层：上排 2 张大主打交互卡 -->
    <div class="mt-10 grid grid-cols-1 gap-6 lg:grid-cols-2">
      <!-- 主打卡 1：切源与音量 -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 40 })}
        style:--led-aura={activeLedAura}
        class="site-card site-card-spotlight led-aura-card flex flex-col justify-between gap-8 p-7 sm:p-8"
      >
        <span class="led-top-beam pointer-events-none absolute top-0 right-8 left-8 h-[2px]" aria-hidden="true"></span>

        <div>
          <div class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-2.5">
              <span class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]">
                <Radio size={18} aria-hidden="true" />
              </span>
              <h3 class="text-lg font-semibold text-[var(--ink)]">
                {isZh ? '切源与音量直控' : '5-Input Switch & Volume'}
              </h3>
            </div>
            <span class="led-rate-badge font-metrology inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs text-[var(--ink-secondary)]">
              <span
                class="inline-flex h-2 w-2 shrink-0 rounded-full"
                style:background-color={activeInput.ledColor}
                style:box-shadow={getLedDotShadow(activeInput, true)}
                aria-hidden="true"
              ></span>
              <span>{activeInput.rate}</span>
            </span>
          </div>

          <p class="mt-3 text-sm text-[var(--ink-secondary)]">
            {isZh
              ? '点选色标直切 5 路输入，跨采样率切换全程软静音防爆音。'
              : 'Click any source directly—pop-free soft-mute across 48k/96k rate changes.'}
          </p>
        </div>

        <div class="space-y-4">
          <SiteSpringSegment
            options={inputOptions}
            value={activeInputId}
            onchange={(id) => (activeInputId = id)}
            role="group"
            variant="card"
            layout="grid"
            radius="12px"
            accentColor={activeLedAura}
            ariaLabel={isZh ? '五路输入源切换器' : '5-input hardware switcher'}
            containerClass="grid-cols-2 gap-1.5 rounded-[18px] bg-[var(--bg-subtle)] p-1.5 sm:grid-cols-5"
            itemClass="flex flex-col items-start rounded-[12px] px-2.5 py-3 text-left last:col-span-2 sm:px-1.5 sm:last:col-span-1 xl:px-3"
          >
            {#snippet item(opt, active)}
              <span class="relative z-10 flex w-full items-center justify-between gap-1">
                <span
                  class={['relative inline-flex h-2.5 w-2.5 shrink-0 rounded-full', active ? 'led-dot-pulse' : '']}
                  style:background-color={getInputMeta(opt.value).ledColor}
                  style:box-shadow={getLedDotShadow(getInputMeta(opt.value), active)}
                  aria-hidden="true"
                ></span>
                <span class="text-[11px] text-[var(--ink-muted)]">
                  {pickText(getInputMeta(opt.value).ledName, siteState.locale)}
                </span>
              </span>
              <span
                class={[
                  'relative z-10 mt-3 whitespace-nowrap text-xs font-semibold',
                  active ? 'text-[var(--ink)]' : 'text-[var(--ink-secondary)]',
                ]}
              >
                {opt.label}
              </span>
            {/snippet}
          </SiteSpringSegment>

          <p class="m-0 text-xs text-[var(--ink-muted)]">
            {pickText(activeInput.note, siteState.locale)}
          </p>
        </div>
      </article>

      <!-- 主打卡 2：18 段 PEQ 交互频响曲线 -->
      <CapabilitiesPeqCard />
    </div>

    <!-- 第二层：下排 3 张轻量精简卡（零灰框、零内嵌状态盒） -->
    <div class="mt-6 grid grid-cols-1 gap-6 md:grid-cols-3">
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 40 })}
        class="site-card site-card-spotlight flex flex-col justify-between gap-6 p-7"
      >
        <div>
          <span class="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]">
            <Gauge size={18} aria-hidden="true" />
          </span>
          <h3 class="mt-4 text-base font-semibold text-[var(--ink)]">
            {isZh ? '声道与灯光精控' : 'Balance & LED Control'}
          </h3>
          <p class="mt-2 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {isZh
              ? '0.05 dB 精细校回声像中心，支持主副箱互换与夜间面板灯无级调暗或熄屏。'
              : 'Recenter stereo imaging in 0.05 dB steps, swap L/R placement, and dim or blackout the front LED.'}
          </p>
        </div>
        <div class="font-metrology text-xs text-[var(--ink-muted)]">
          {isZh ? '0.05 dB 步进 · 夜间一键熄屏' : '0.05 dB steps · Night blackout'}
        </div>
      </article>

      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 80 })}
        class="site-card site-card-spotlight flex flex-col justify-between gap-6 p-7"
      >
        <div>
          <span class="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-[var(--safe-soft)] text-[var(--safe)]">
            <Sparkles size={18} aria-hidden="true" />
          </span>
          <h3 class="mt-4 text-base font-semibold text-[var(--ink)]">
            {isZh ? '水月雨社区无损试听' : 'Lossless Community Audition'}
          </h3>
          <p class="mt-2 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {isZh
              ? '浏览并试听社区精选曲线，支持双区云同步；退出试听即 100% 还原原调音。'
              : 'Browse and audition community curves with cloud sync—exit anytime to restore your own EQ 100%.'}
          </p>
        </div>
        <a
          href={MOONDROP_HUB_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="hub-link font-metrology inline-flex w-fit items-center gap-1 text-xs font-medium text-[var(--accent)] no-underline underline-offset-4 hover:underline"
        >
          <span>hub.moondroplab.tech</span>
          <ArrowUpRight size={13} aria-hidden="true" class="hub-link-arrow" />
        </a>
      </article>

      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 120 })}
        class="site-card site-card-spotlight flex flex-col justify-between gap-6 p-7"
      >
        <div>
          <span class="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-[var(--warm-soft)] text-[var(--warm)]">
            <Bot size={18} aria-hidden="true" />
          </span>
          <h3 class="mt-4 text-base font-semibold text-[var(--ink)]">
            {isZh ? '只读 AI 声学顾问' : 'Read-Only AI Advisor'}
          </h3>
          <p class="mt-2 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {isZh
              ? '用大白话描述听感即可获得调音建议，支持自有云端或本地模型，改动由你确认。'
              : 'Ask in plain language with your own cloud or local model—AI gives advice and never edits your speaker.'}
          </p>
        </div>
        <div class="text-xs text-[var(--ink-muted)]">
          {isZh ? '严格只读 · 内置声学与功能词典' : 'Read-only · Built-in Audio & App Glossary'}
        </div>
      </article>
    </div>

    <!-- 第三层：原生轻巧隐私与可选桌面伙伴（干净横向精简条） -->
    <article
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 80 })}
      style:--mascot-halo={activeMascotHalo}
      class="site-card site-card-spotlight mt-6 p-6 sm:px-8 sm:py-6"
    >
      <div class="flex flex-col items-start justify-between gap-6 md:flex-row md:items-center">
        <div class="max-w-[540px]">
          <div class="flex items-center gap-2.5">
            <span class="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-[var(--r-control)] bg-[var(--sakura-soft)] text-[var(--sakura)]">
              <Cpu size={16} aria-hidden="true" />
            </span>
            <h3 class="text-base font-semibold text-[var(--ink)]">
              {isZh ? '原生轻巧、零遥测隐私与可选桌面伙伴' : 'Whisper-Light Privacy & Optional Desk Companion'}
            </h3>
          </div>
          <p class="mt-2 text-sm text-[var(--ink-secondary)]">
            {isZh
              ? '本地离线存储、常驻安静省电；支持米娅 / 小晴 / 露娜随乐陪伴，工作时也可一键切入纯净模式隐藏。'
              : 'Local-first storage and whisper-light residency—invite Mia, Haru, or Luna, or hide everything in Pure Mode.'}
          </p>
          <div class="mt-4 max-w-[260px]">
            <SiteSpringSegment
              options={mascotOptions}
              value={activeMascotId}
              onchange={(id) => selectMascot(id)}
              role="group"
              variant="glass"
              layout="grid"
              radius="10px"
              accentColor={activeMascotHalo}
              ariaLabel={isZh ? '切换声学伙伴角色' : 'Switch acoustic companion'}
              containerClass="w-full grid-cols-3 gap-1 rounded-[14px] bg-[var(--bg-subtle)] p-1"
              itemClass="rounded-[10px] px-2 py-1.5 text-center text-xs font-medium"
            >
              {#snippet item(opt, active)}
                <span class={['relative z-10 whitespace-nowrap', active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]']}>
                  {opt.label}
                </span>
              {/snippet}
            </SiteSpringSegment>
          </div>
        </div>

        <button
          type="button"
          onclick={toggleMascotMood}
          aria-pressed={mascotHappy}
          class="pressable flex shrink-0 items-center gap-4 rounded-[20px] p-2 pr-3 text-left hover:bg-[var(--bg-subtle)]"
        >
          <div class="mascot-stage relative flex h-20 w-20 shrink-0 items-center justify-center overflow-hidden rounded-[12px]">
            <span class="mascot-halo-ring" aria-hidden="true"></span>
            {#key `${activeMascotId}-${mascotHappy}-${mascotPulseKey}`}
              <img
                src={mascotHappy ? activeMascot.happySrc : activeMascot.idleSrc}
                alt={`${pickText(activeMascot.name, siteState.locale)} — ${pickText(activeMascot.role, siteState.locale)}`}
                width="320"
                height="320"
                loading="lazy"
                decoding="async"
                class="mascot-portrait-pop relative z-10 h-full w-full object-contain"
              />
            {/key}
          </div>
          <div class="max-w-[200px]">
            <div class="text-sm font-semibold text-[var(--ink)]">
              {pickText(activeMascot.name, siteState.locale)}
            </div>
            <div class="mt-0.5 text-xs text-[var(--ink-muted)]">
              {pickText(mascotHappy ? activeMascot.happyQuote : activeMascot.idleQuote, siteState.locale)}
            </div>
          </div>
        </button>
      </div>
    </article>
  </div>
</section>

<style>
  .led-aura-card {
    border-color: color-mix(in srgb, var(--led-aura) 22%, var(--border));
  }

  .led-top-beam {
    position: absolute;
    z-index: 3;
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--led-aura) 64%, transparent) 50%,
      transparent 100%
    );
    opacity: 0.68;
  }

  .led-rate-badge {
    border-color: color-mix(in srgb, var(--led-aura) 26%, var(--border));
    background-color: color-mix(in srgb, var(--led-aura) 7%, var(--bg-subtle));
  }

  .led-dot-pulse {
    animation: led-soft-pulse 2.2s var(--ease-in-out) infinite;
  }

  @keyframes led-soft-pulse {
    0%,
    100% {
      transform: scale(1);
      opacity: 1;
    }
    50% {
      transform: scale(1.18);
      opacity: 0.85;
    }
  }

  .mascot-stage {
    background: radial-gradient(
      circle at 50% 50%,
      color-mix(in srgb, var(--mascot-halo) 20%, transparent),
      transparent 72%
    );
  }

  .mascot-halo-ring {
    position: absolute;
    width: 58px;
    height: 58px;
    border-radius: 9999px;
    border: 1.5px solid color-mix(in srgb, var(--mascot-halo) 42%, transparent);
    pointer-events: none;
    animation: mascot-acoustic-ring 3.2s var(--ease-out) infinite;
  }

  @keyframes mascot-acoustic-ring {
    0% {
      opacity: 0.55;
      transform: scale(0.84);
    }
    100% {
      opacity: 0;
      transform: scale(1.48);
    }
  }

  @keyframes mascot-pop-in {
    0% {
      opacity: 0.25;
      transform: translate3d(0, 6px, 0) scale(0.92);
    }
    70% {
      opacity: 1;
      transform: translate3d(0, -1px, 0) scale(1.03);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  .mascot-portrait-pop {
    animation: mascot-pop-in 360ms var(--ease-spring-pop) both;
  }

  .hub-link :global(.hub-link-arrow) {
    transition: transform 200ms var(--ease-out);
  }

  @media (hover: hover) and (pointer: fine) {
    .hub-link:hover :global(.hub-link-arrow) {
      transform: translate3d(1.5px, -1.5px, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .led-dot-pulse,
    .mascot-halo-ring,
    .mascot-portrait-pop {
      animation: none;
    }

    .hub-link :global(.hub-link-arrow) {
      transition-duration: 0.01ms;
    }
  }
</style>
