<script lang="ts">
import { ArrowUpRight, Bot, Cpu, Gauge, Radio, SlidersHorizontal, Sparkles } from '@lucide/svelte';
import {
  computeCurvePaths,
  PEQ_PREVIEW_PRESETS,
  type PeqBandSpec,
  sampleCurvePoint,
} from '../lib/acoustic-curve';
import { FLAGSHIP_MASCOTS, HARDWARE_INPUTS, MOONDROP_HUB_URL, pickText } from '../lib/site-data';
import {
  prefersReducedMotion,
  SPRING_CURVE,
  type SpringState1D,
  scrollReveal,
  spotlightCard,
  stepSpring1D,
} from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';

let activeInputId = $state<'bt' | 'usb' | 'aux' | 'opt' | 'coax'>('usb');
let activePresetId = $state<string>('vdsf');
let activeMascotId = $state<'mia' | 'haru' | 'luna'>('mia');
let mascotHappy = $state(false);
let mascotPulseKey = $state(0);

let isZh = $derived(siteState.locale === 'zh-CN');
let isDark = $derived(siteState.resolvedScheme === 'dark');

let activeInput = $derived(
  HARDWARE_INPUTS.find((item) => item.id === activeInputId) ?? HARDWARE_INPUTS[1],
);
let activePreset = $derived(
  PEQ_PREVIEW_PRESETS.find((item) => item.id === activePresetId) ?? PEQ_PREVIEW_PRESETS[1],
);
let activeMascot = $derived(
  FLAGSHIP_MASCOTS.find((item) => item.id === activeMascotId) ?? FLAGSHIP_MASCOTS[0],
);

// USB 白灯在浅色外观下使用光学蓝高光边框保证清晰对比，深色下使用高亮冷白光晕
let activeLedAura = $derived(
  activeInput.id === 'usb' ? (isDark ? '#e2e8f0' : '#0062d1') : activeInput.ledColor,
);

let inputOptions = $derived<readonly SpringSegmentOption<'bt' | 'usb' | 'aux' | 'opt' | 'coax'>[]>(
  HARDWARE_INPUTS.map((item) => ({
    value: item.id,
    label: pickText(item.name, siteState.locale),
  })),
);

let presetOptions = $derived<readonly SpringSegmentOption<string>[]>(
  PEQ_PREVIEW_PRESETS.map((preset) => ({
    value: preset.id,
    label: isZh ? preset.labelZh : preset.labelEn,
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

// 60fps 弹簧平滑形变 PEQ 曲线与沿曲线滑移的共振光珠（等比动态宽度 viewBox，零移动端椭圆拉伸）
const SVG_H = 132;
const PAD_X = 12;
const PAD_Y = 14;
const FREQ_TICKS = ['20 Hz', '100', '1 kHz', '5k', '20k'] as const;

const initialBands = PEQ_PREVIEW_PRESETS[1].bands;
let renderedBands = $state.raw<readonly PeqBandSpec[]>(initialBands);
let renderedPreGain = $state<number>(PEQ_PREVIEW_PRESETS[1].preGainDb);
let formattedPreGain = $derived(
  Math.abs(renderedPreGain) < 0.05 ? '0.0' : renderedPreGain.toFixed(1),
);
let stageWidth = $state<number>(420);
let peqStageEl = $state<HTMLElement | null>(null);
let resonanceBeadEl = $state<HTMLElement | null>(null);

let svgW = $derived(Math.max(240, Math.round(stageWidth)));
let curve = $derived(computeCurvePaths(renderedBands, svgW, SVG_H, PAD_X, PAD_Y, 92));

interface BandSprings {
  logFreq: SpringState1D;
  gainDb: SpringState1D;
  q: SpringState1D;
}

const bandSprings: BandSprings[] = initialBands.map((b) => ({
  logFreq: { value: Math.log10(b.freqHz), velocity: 0 },
  gainDb: { value: b.gainDb, velocity: 0 },
  q: { value: b.q, velocity: 0 },
}));
const preGainSpring: SpringState1D = { value: PEQ_PREVIEW_PRESETS[1].preGainDb, velocity: 0 };

let morphRafId = 0;
let morphLastTime = 0;
let currentBandsRef: readonly PeqBandSpec[] = initialBands;

$effect(() => {
  const targetPreset = activePreset;
  const targetBands = targetPreset.bands;

  if (prefersReducedMotion()) {
    for (let i = 0; i < bandSprings.length; i++) {
      const tb = targetBands[i] ?? targetBands[targetBands.length - 1];
      bandSprings[i].logFreq = { value: Math.log10(tb.freqHz), velocity: 0 };
      bandSprings[i].gainDb = { value: tb.gainDb, velocity: 0 };
      bandSprings[i].q = { value: tb.q, velocity: 0 };
    }
    preGainSpring.value = targetPreset.preGainDb;
    preGainSpring.velocity = 0;
    renderedBands = targetBands;
    currentBandsRef = targetBands;
    renderedPreGain = targetPreset.preGainDb;
    return;
  }

  const tickMorph = (now: number) => {
    const dt = morphLastTime === 0 ? 1 / 60 : (now - morphLastTime) / 1000;
    morphLastTime = now;

    let allSettled = stepSpring1D(preGainSpring, targetPreset.preGainDb, dt, SPRING_CURVE);
    const nextBands: PeqBandSpec[] = [];

    for (let i = 0; i < bandSprings.length; i++) {
      const tb = targetBands[i] ?? targetBands[targetBands.length - 1];
      const sp = bandSprings[i];
      const sFreq = stepSpring1D(sp.logFreq, Math.log10(tb.freqHz), dt, SPRING_CURVE);
      const sGain = stepSpring1D(sp.gainDb, tb.gainDb, dt, SPRING_CURVE);
      const sQ = stepSpring1D(sp.q, tb.q, dt, SPRING_CURVE);
      if (!sFreq || !sGain || !sQ) {
        allSettled = false;
      }
      nextBands.push({
        id: tb.id,
        freqHz: Math.max(20, Math.min(20000, 10 ** sp.logFreq.value)),
        gainDb: sp.gainDb.value,
        q: Math.max(0.25, sp.q.value),
        type: tb.type,
      });
    }

    if (allSettled) {
      renderedBands = targetBands;
      currentBandsRef = targetBands;
      renderedPreGain = targetPreset.preGainDb;
      morphRafId = 0;
      morphLastTime = 0;
      return;
    }

    renderedBands = nextBands;
    currentBandsRef = nextBands;
    renderedPreGain = preGainSpring.value;
    morphRafId = window.requestAnimationFrame(tickMorph);
  };

  if (morphRafId !== 0) {
    window.cancelAnimationFrame(morphRafId);
    morphRafId = 0;
  }
  morphLastTime = 0;
  morphRafId = window.requestAnimationFrame(tickMorph);

  return () => {
    if (morphRafId !== 0) {
      window.cancelAnimationFrame(morphRafId);
      morphRafId = 0;
    }
  };
});

// 沿频响曲线匀速扫描的声学共振光珠（HTML 独立合成层 + 缓存容器尺寸，零 SVG Layout 开销）
$effect(() => {
  const stage = peqStageEl;
  const bead = resonanceBeadEl;
  if (!stage || !bead) {
    return;
  }

  let rafId = 0;
  let lastTime = 0;
  let phase = 0.22;
  let isVisible = false;
  let isTabVisible = !document.hidden;
  let stageW = Math.max(240, stage.clientWidth || 420);
  let stageH = SVG_H;

  const updateBead = () => {
    const t = 0.04 + (0.5 - 0.5 * Math.cos(phase)) * 0.92;
    const pt = sampleCurvePoint(currentBandsRef, t, stageW, stageH, PAD_X, PAD_Y);
    bead.style.transform = `translate3d(${pt.x.toFixed(2)}px, ${pt.y.toFixed(2)}px, 0)`;
  };

  const stop = () => {
    if (rafId !== 0) {
      window.cancelAnimationFrame(rafId);
      rafId = 0;
    }
    lastTime = 0;
  };

  const frame = (now: number) => {
    if (!isVisible || !isTabVisible) {
      stop();
      return;
    }
    const dt = lastTime === 0 ? 1 / 60 : Math.min((now - lastTime) / 1000, 0.05);
    lastTime = now;
    phase += dt * 0.78;
    updateBead();
    rafId = window.requestAnimationFrame(frame);
  };

  const start = () => {
    if (prefersReducedMotion()) {
      updateBead();
      return;
    }
    if (rafId === 0 && isVisible && isTabVisible) {
      lastTime = 0;
      rafId = window.requestAnimationFrame(frame);
    }
  };

  if (Math.abs(stageW - stageWidth) >= 2) {
    stageWidth = stageW;
  }
  updateBead();

  const ro =
    typeof ResizeObserver !== 'undefined'
      ? new ResizeObserver((entries) => {
          const entry = entries[0];
          const nextW = Math.max(240, Math.round(entry?.contentRect.width || stageW));
          if (nextW !== stageW) {
            stageW = nextW;
            stageWidth = nextW;
            updateBead();
          }
        })
      : null;
  ro?.observe(stage);

  const io =
    'IntersectionObserver' in window
      ? new IntersectionObserver(
          (entries) => {
            isVisible = entries.some((e) => e.isIntersecting);
            if (isVisible && isTabVisible) {
              start();
            } else {
              stop();
            }
          },
          { threshold: 0.05 },
        )
      : null;
  io?.observe(stage);

  const onVis = () => {
    isTabVisible = !document.hidden;
    if (isTabVisible && isVisible) {
      start();
    } else {
      stop();
    }
  };
  document.addEventListener('visibilitychange', onVis);

  return () => {
    stop();
    ro?.disconnect();
    io?.disconnect();
    document.removeEventListener('visibilitychange', onVis);
  };
});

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

function getMascotMeta(id: 'mia' | 'haru' | 'luna') {
  return FLAGSHIP_MASCOTS.find((m) => m.id === id) ?? FLAGSHIP_MASCOTS[0];
}

function toggleMascotMood() {
  mascotHappy = !mascotHappy;
  mascotPulseKey += 1;
}
</script>

<section id="capabilities" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="max-w-[680px]" {@attach scrollReveal({ delayMs: 0 })}>
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
        {isZh ? '每天打开电脑都会用到的 6 项好体验' : 'Six everyday upgrades you feel right away'}
      </h2>
      <p class="mt-3 text-base text-[var(--ink-secondary)]">
        {#if isZh}
          把高频切源、专业调音、声道灯光精控、社区无损试听、只读 AI 顾问与轻巧隐私收纳进同一套安静克制的工作台。点击下方卡片可直接体验交互效果。
        {:else}
          Pop-free input switching, 18-band EQ, fine balance & LED control, lossless community auditioning, read-only AI guidance, and whisper-light privacy in one cohesive studio.
        {/if}
      </p>
    </div>

    <div class="mt-10 grid grid-cols-1 gap-5 lg:grid-cols-12">
      <!-- Card 1 (7 cols): 静音无爆音切源与五路直切 + 实时 LED 光晕 -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 40 })}
        style:--led-aura={activeLedAura}
        class="site-card site-card-spotlight led-aura-card flex flex-col justify-between gap-5 p-6 sm:p-7 lg:col-span-7"
      >
        <!-- 顶部实时硬件 LED 光学细流光条 -->
        <span class="led-top-beam pointer-events-none absolute top-0 right-8 left-8 h-[2px]" aria-hidden="true"></span>

        <div>
          <div class="flex items-center justify-between gap-3">
            <div class="flex min-w-0 items-center gap-2.5">
              <span
                class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]"
              >
                <Radio size={18} aria-hidden="true" />
              </span>
              <h3 class="text-lg font-semibold text-[var(--ink)]">
                {isZh ? '静音无爆音切源，告别背面盲按' : 'Pop-Free 5-Input Direct Switching'}
              </h3>
            </div>
            <span
              class="led-rate-badge font-metrology inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full border px-2.5 py-1 text-xs text-[var(--ink-secondary)]"
            >
              <span
                class="led-dot-live relative inline-flex h-2 w-2 shrink-0 rounded-full"
                style:background-color={activeInput.ledColor}
                style:box-shadow={activeInput.ledRingLight ? 'inset 0 0 0 1px rgba(16,19,26,0.3)' : `0 0 8px ${activeLedAura}`}
                aria-hidden="true"
              ></span>
              <span class="stable-inline-stack justify-items-end">
                {#each HARDWARE_INPUTS as input (input.id)}
                  <span
                    class="stable-stack-item whitespace-nowrap"
                    data-active={input.id === activeInputId ? 'true' : 'false'}
                    aria-hidden={input.id !== activeInputId ? 'true' : undefined}
                  >
                    {input.rate}
                  </span>
                {/each}
              </span>
            </span>
          </div>

          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              点一下直接切到蓝牙、USB、AUX、光纤或同轴，不用再伸手摸背面旋钮一格格盲切；切源自带软静音防爆音与快速切源防断联保护，指示灯色标与实时采样率一眼看清。
            {:else}
              Jump directly to Bluetooth, USB, AUX, Optical, or Coaxial with a single click—no more cycling the rear knob. Soft-mute prevents loud pops and anti-drop protection keeps rapid switches rock solid.
            {/if}
          </p>

          <!-- 三项桌面主控亮点条 -->
          <div class="mt-5 grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5">
              <div class="text-xs font-semibold text-[var(--ink)]">
                {isZh ? 'USB 键盘音量键直控' : 'USB OS Volume Keys'}
              </div>
              <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                {isZh ? '内存实时生效，不损存储' : 'Keyboard keys, zero storage wear'}
              </div>
            </div>
            <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5">
              <div class="text-xs font-semibold text-[var(--ink)]">
                {isZh ? '开机默认输入源' : 'Power-On Default'}
              </div>
              <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                {isZh ? '开机直达常用通道不折腾' : 'Boot straight to your main source'}
              </div>
            </div>
            <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5">
              <div class="text-xs font-semibold text-[var(--ink)]">
                {isZh ? '快速切源防断联' : 'Anti-Drop Switching'}
              </div>
              <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                {isZh ? '连切 USB 不断线，休眠秒连' : 'No drops on fast USB switches'}
              </div>
            </div>
          </div>
        </div>

        <!-- 弹性液态玻璃五路色标交互切换器 -->
        <div
          class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5"
        >
          <SiteSpringSegment
            options={inputOptions}
            value={activeInputId}
            onchange={(id) => (activeInputId = id)}
            role="group"
            variant="card"
            layout="grid"
            radius="var(--r-control)"
            accentColor={activeLedAura}
            ariaLabel={isZh ? '五路输入源切换器' : '5-input hardware switcher'}
            containerClass="grid-cols-2 gap-2 sm:grid-cols-5"
            itemClass="flex flex-col items-start rounded-[var(--r-control)] px-3 py-2.5 text-left"
          >
            {#snippet item(opt, active)}
              <span class="relative z-10 flex w-full items-center justify-between gap-1">
                <span
                  class={['relative inline-flex h-2.5 w-2.5 shrink-0 rounded-full', active ? 'led-dot-pulse' : '']}
                  style:background-color={getInputMeta(opt.value).ledColor}
                  style:box-shadow={getInputMeta(opt.value).ledRingLight ? 'inset 0 0 0 1px rgba(16,19,26,0.28)' : active ? `0 0 10px ${getInputMeta(opt.value).ledColor}` : 'none'}
                  aria-hidden="true"
                ></span>
                <span class="text-[11px] text-[var(--ink-muted)]">
                  {pickText(getInputMeta(opt.value).ledName, siteState.locale)}
                </span>
              </span>
              <span
                class={[
                  'relative z-10 mt-2 text-xs font-semibold',
                  active ? 'text-[var(--ink)]' : 'text-[var(--ink-secondary)]',
                ]}
              >
                {opt.label}
              </span>
            {/snippet}
          </SiteSpringSegment>

          <div class="stable-stack mt-3 border-t border-[var(--border)] pt-3 text-xs">
            {#each HARDWARE_INPUTS as input (input.id)}
              <div
                class="stable-stack-item flex flex-wrap items-center justify-between gap-2"
                data-active={input.id === activeInputId ? 'true' : 'false'}
                aria-hidden={input.id !== activeInputId ? 'true' : undefined}
              >
                <div class="flex items-center gap-2 text-[var(--ink)]">
                  <span
                    class="inline-block h-2 w-2 shrink-0 rounded-full"
                    style:background-color={input.ledColor}
                    style:box-shadow={input.ledRingLight ? 'inset 0 0 0 1px rgba(16,19,26,0.35)' : `0 0 8px ${input.id === 'usb' ? (isDark ? '#e2e8f0' : '#0062d1') : input.ledColor}`}
                    aria-hidden="true"
                  ></span>
                  <span class="font-medium">{pickText(input.codec, siteState.locale)}</span>
                </div>
                <span class="text-[11px] text-[var(--ink-muted)]">
                  {pickText(input.channel, siteState.locale)}
                </span>
              </div>
            {/each}
          </div>
        </div>
      </article>

      <!-- Card 2 (5 cols): 120fps 参数均衡与声学测量（60fps 曲线形变 + 巡游共振光珠） -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 110 })}
        class="site-card site-card-spotlight flex flex-col justify-between p-6 sm:p-7 lg:col-span-5"
      >
        <div>
          <div class="flex items-center justify-between gap-2">
            <div class="flex min-w-0 items-center gap-2.5">
              <span
                class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--warm-soft)] text-[var(--warm)]"
              >
                <SlidersHorizontal size={18} aria-hidden="true" />
              </span>
              <h3 class="text-lg font-semibold text-[var(--ink)]">
                {isZh ? '18 段专业调音与实时曲线' : '18-Band Pro PEQ & Live Curve'}
              </h3>
            </div>
            <span class="stable-inline-stack font-metrology shrink-0 justify-items-end whitespace-nowrap text-xs font-medium text-[var(--ink-muted)]">
              <span class="stable-stack-item" data-active="false" aria-hidden="true">
                {isZh ? '余量 -4.0 dB' : 'Gain -4.0 dB'}
              </span>
              <span class="stable-stack-item" data-active="true">
                {isZh ? `余量 ${formattedPreGain} dB` : `Gain ${formattedPreGain} dB`}
              </span>
            </span>
          </div>

          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              实时拖动频响曲线边听边调，全程内存即时试听不损耗存储寿命；支持一键 AutoEQ、房间麦克风校准、APO / REW 曲线互通，并自带调音防削波预压与高音单元分频安全保护。
            {:else}
              Shape frequency response live with zero-wear instant RAM preview. Includes one-click AutoEQ, room calibration with safety limits, Equalizer APO / REW import & export, anti-clipping gain protection, and tweeter crossover safety.
            {/if}
          </p>
        </div>

        <!-- 实时二阶 Biquad 频响曲线演示（等比动态宽度 SVG + 独立 HTML 频率刻度，零拉伸变形） -->
        <div class="mt-5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3">
          <div bind:this={peqStageEl} class="relative h-[132px] w-full">
            <svg
              viewBox={`0 0 ${svgW} ${SVG_H}`}
              role="img"
              aria-label={isZh ? '交互式参数均衡频响曲线预览' : 'Interactive parametric EQ frequency response preview'}
              class="block h-full w-full overflow-visible"
            >
              <defs>
                <linearGradient id="peq-fill-grad" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.3" />
                  <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.01" />
                </linearGradient>
              </defs>
              <!-- 网格基准线 -->
              {#each [18, 42, 66, 90, 114] as gy (gy)}
                <line
                  x1={PAD_X}
                  y1={gy}
                  x2={svgW - PAD_X}
                  y2={gy}
                  stroke={gy === 66 ? 'var(--border-strong)' : 'var(--border)'}
                  stroke-dasharray={gy === 66 ? '3 3' : undefined}
                  stroke-width="1"
                />
              {/each}

              <!-- 频响面积与曲线 -->
              <path d={curve.areaPath} fill="url(#peq-fill-grad)" />
              <path
                data-peq-curve-path
                d={curve.linePath}
                fill="none"
                stroke="var(--accent)"
                stroke-width="2.35"
                stroke-linecap="round"
                stroke-linejoin="round"
              />

              <!-- 频段控制节点（等比坐标，全视口保持正圆） -->
              {#each curve.nodes as node (node.id)}
                <circle
                  cx={node.x}
                  cy={node.y}
                  r="4.2"
                  fill="var(--surface)"
                  stroke="var(--accent)"
                  stroke-width="2"
                />
              {/each}
            </svg>

            <!-- 沿频响曲线滑移的 HTML GPU 合成共振光珠（0 SVG Layout） -->
            <span
              bind:this={resonanceBeadEl}
              class="peq-resonance-bead pointer-events-none absolute top-0 left-0"
              aria-hidden="true"
            ></span>
          </div>

          <!-- 独立 HTML 对数频率刻度，避免 SVG 非等比压扁字体 -->
          <div
            class="font-metrology mt-1 flex items-center justify-between px-2.5 text-[10px] leading-none text-[var(--ink-muted)]"
            aria-hidden="true"
          >
            {#each FREQ_TICKS as tick (tick)}
              <span>{tick}</span>
            {/each}
          </div>

          <!-- 弹性液态玻璃 PEQ 预设切换条 -->
          <div class="mt-2.5">
            <SiteSpringSegment
              options={presetOptions}
              value={activePresetId}
              onchange={(id) => (activePresetId = id)}
              role="group"
              variant="accent"
              layout="grid"
              radius="12px"
              ariaLabel={isZh ? '参数均衡预设切换' : 'Parametric EQ preset switcher'}
              containerClass="grid-cols-2 gap-1 rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-1 sm:grid-cols-4"
              itemClass="rounded-xl px-1.5 py-1.5 text-center text-[11px] font-medium whitespace-nowrap"
            >
              {#snippet item(opt, active)}
                <span
                  class={[
                    'relative z-10',
                    active ? 'font-semibold text-[var(--on-accent)]' : 'text-[var(--ink-secondary)]',
                  ]}
                >
                  {opt.label}
                </span>
              {/snippet}
            </SiteSpringSegment>
          </div>
          <div class="stable-stack mt-2 text-xs text-[var(--ink-muted)]">
            {#each PEQ_PREVIEW_PRESETS as preset (preset.id)}
              <p
                class="stable-stack-item m-0"
                data-active={preset.id === activePresetId ? 'true' : 'false'}
                aria-hidden={preset.id !== activePresetId ? 'true' : undefined}
              >
                {isZh ? preset.summaryZh : preset.summaryEn}
              </p>
            {/each}
          </div>
        </div>
      </article>

      <!-- Card 3 (4 cols): 0.05 dB 声道平衡与夜间灯光精控 -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 40 })}
        class="site-card site-card-spotlight flex flex-col justify-between p-6 sm:p-7 lg:col-span-4"
      >
        <div>
          <div class="flex items-center gap-2.5">
            <span
              class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]"
            >
              <Gauge size={18} aria-hidden="true" />
            </span>
            <h3 class="text-lg font-semibold text-[var(--ink)]">
              {isZh ? '0.05 dB 声道与灯光精控' : '0.05 dB Balance & LED Control'}
            </h3>
          </div>
          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              桌面摆放偏左偏右？用 0.05 dB 步进精准校回结像中心；主副箱也能安全互换左右声道。夜间关灯听歌时，还能把刺眼的面板灯无级调暗或一键熄屏。
            {:else}
              Sitting slightly off-center? Dial your stereo center back in 0.05 dB steps, safely swap L/R speaker placement, and dim or blackout the front LED for late-night listening.
            {/if}
          </p>
        </div>

        <ul class="mt-5 space-y-2 border-t border-[var(--border-subtle)] pt-4 text-xs text-[var(--ink-secondary)]">
          <li class="flex items-center justify-between gap-2">
            <span>{isZh ? '左右声道精细平衡' : 'Precision L/R balance'}</span>
            <span class="font-metrology font-semibold text-[var(--ink)]">0.05 dB</span>
          </li>
          <li class="flex items-center justify-between gap-2">
            <span>{isZh ? '主副箱互换与单声道监听' : 'L/R swap & mono check'}</span>
            <span class="font-medium text-[var(--ink)]">{isZh ? '持久记忆' : 'Persistent'}</span>
          </li>
          <li class="flex items-center justify-between gap-2">
            <span>{isZh ? '面板指示灯 & 自动休眠' : 'Front LED & sleep timer'}</span>
            <span class="font-medium text-[var(--ink)]">{isZh ? '无级调光 / 熄屏' : 'Dim / Blackout'}</span>
          </li>
        </ul>
      </article>

      <!-- Card 4 (4 cols): 水月雨社区无损试听 -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 80 })}
        class="site-card site-card-spotlight flex flex-col justify-between p-6 sm:p-7 lg:col-span-4"
      >
        <div>
          <div class="flex items-center gap-2.5">
            <span
              class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--safe-soft)] text-[var(--safe)]"
            >
              <Sparkles size={18} aria-hidden="true" />
            </span>
            <h3 class="text-lg font-semibold text-[var(--ink)]">
              {isZh ? '水月雨社区无损试听' : 'Lossless Community Audition'}
            </h3>
          </div>
          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              直接浏览、收藏并试听水月雨官方社区（<a
                href={MOONDROP_HUB_URL}
                target="_blank"
                rel="noopener noreferrer"
                class="hub-link inline-flex items-baseline gap-0.5 font-medium text-[var(--accent)] no-underline underline-offset-4 hover:underline"
              ><span>hub.moondroplab.tech</span><ArrowUpRight size={12} aria-hidden="true" class="hub-link-arrow shrink-0 self-center" /></a>）的精选曲线，支持中国区与国际区账号云同步。试听不满意退出即 100% 无损还原，再也不怕覆盖自己的调音。
            {:else}
              Browse and audition community curves straight from <a
                href={MOONDROP_HUB_URL}
                target="_blank"
                rel="noopener noreferrer"
                class="hub-link inline-flex items-baseline gap-0.5 font-medium text-[var(--accent)] no-underline underline-offset-4 hover:underline"
              ><span>hub.moondroplab.tech</span><ArrowUpRight size={12} aria-hidden="true" class="hub-link-arrow shrink-0 self-center" /></a> with CN &amp; Global cloud sync. Exit auditioning anytime to restore your own tuning 100% losslessly.
            {/if}
          </p>
        </div>

        <div class="mt-5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5">
          <div class="flex items-center justify-between gap-2">
            <a
              href={MOONDROP_HUB_URL}
              target="_blank"
              rel="noopener noreferrer"
              class="hub-link font-metrology inline-flex min-w-0 items-center gap-1 rounded-md text-xs font-medium text-[var(--ink)] no-underline underline-offset-4 hover:text-[var(--accent)] hover:underline"
            >
              <span class="truncate">hub.moondroplab.tech</span>
              <ArrowUpRight size={12} aria-hidden="true" class="hub-link-arrow shrink-0 text-[var(--accent)]" />
            </a>
            <span
              class="shrink-0 rounded-full bg-[var(--safe-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--safe)]"
            >
              {isZh ? '退出自动还原' : '100% Restore'}
            </span>
          </div>
          <p class="mt-1.5 mb-0 text-xs text-[var(--ink-secondary)]">
            {isZh
              ? '支持官方参考频响对比、18 段社区曲线直通与我的收藏跨设备同步。'
              : 'Compare target curves, audition 18-band presets, and sync your library across devices.'}
          </p>
        </div>
      </article>

      <!-- Card 5 (4 cols): 只读 AI 声学顾问 -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 120 })}
        class="site-card site-card-spotlight flex flex-col justify-between p-6 sm:p-7 lg:col-span-4"
      >
        <div>
          <div class="flex items-center gap-2.5">
            <span
              class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--warm-soft)] text-[var(--warm)]"
            >
              <Bot size={18} aria-hidden="true" />
            </span>
            <h3 class="text-lg font-semibold text-[var(--ink)]">
              {isZh ? '只读 AI 声学顾问' : 'Read-Only AI Acoustic Advisor'}
            </h3>
          </div>
          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              觉得人声太靠后、低频有点闷，但不知道调哪一段？直接用大白话问内置 AI 顾问。支持接入您自己的云端或本地局域网模型，给出清晰可落地的调音参考。
            {:else}
              Not sure which band fixes muddy bass or recessed vocals? Ask in plain language using your own OpenAI, Claude, Gemini, or local LAN model for clear, actionable tuning advice.
            {/if}
          </p>
        </div>

        <div class="mt-5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-semibold text-[var(--ink)]">
              {isZh ? '严格只读 · 仅提供建议' : 'Strictly Read-Only · Advice Only'}
            </span>
            <span
              class="shrink-0 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] font-medium text-[var(--ink-secondary)]"
            >
              {isZh ? '您来确认' : 'You Decide'}
            </span>
          </div>
          <p class="mt-1.5 mb-0 text-xs text-[var(--ink-secondary)]">
            {isZh
              ? 'AI 仅负责分析当前曲线与听音环境，任何硬件改动都必须由您亲手确认后才会生效。'
              : 'AI analyzes your curve and room notes only—every hardware change stays firmly in your hands.'}
          </p>
        </div>
      </article>

      <!-- Card 6 (12 cols): 轻巧省电、零遥测隐私与三位桌面伴听伙伴 -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 80 })}
        class="site-card site-card-spotlight flex flex-col justify-between p-6 sm:p-7 lg:col-span-12"
      >
        <div class="grid grid-cols-1 items-center gap-6 lg:grid-cols-12 lg:gap-10">
          <div class="lg:col-span-7">
            <div class="flex items-center gap-2.5">
              <span
                class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--sakura-soft)] text-[var(--sakura)]"
              >
                <Cpu size={18} aria-hidden="true" />
              </span>
              <h3 class="text-lg font-semibold text-[var(--ink)]">
                {isZh ? '原生轻巧省电、零遥测隐私与桌面伙伴' : 'Whisper-Light Privacy & Optional Desk Companions'}
              </h3>
            </div>

            <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
              {#if isZh}
                全原生桌面内核常驻后台几乎不占电不发热，零广告、零统计埋点，您的所有调音预设与偏好全留在本地。界面支持浅色 / 深色与原生液态玻璃质感自由组合，既可以安静隐身托盘，也可以唤出原创声学伙伴陪伴听歌。
              {:else}
                A native core stays whisper-light and cool in the background with zero ads, zero telemetry, and local-first preset storage. Customize Light/Dark themes and Liquid Glass freely—or invite an optional companion onto your desk.
              {/if}
            </p>

            <ul class="mt-4 space-y-2 text-xs text-[var(--ink-secondary)]">
              <li class="flex items-start gap-2">
                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--safe)]" aria-hidden="true"></span>
                <span>
                  {isZh
                    ? '100% 开源免费、零后台追踪；登录凭证保存在系统安全钥匙串，离线照样全功能可用'
                    : '100% open source with zero tracking; credentials stay in OS secure storage and core features work offline'}
                </span>
              </li>
              <li class="flex items-start gap-2">
                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--sakura)]" aria-hidden="true"></span>
                <span>
                  {#if isZh}
                    内置三位原创桌面伙伴：星月·米娅、樱羽·小晴与<span class="whitespace-nowrap">夜航·露娜</span>，随音乐律动并支持导入本地自绘立绘
                  {:else}
                    Includes three original companions—Mia, Haru & Luna—with music-reactive poses and custom local artwork support
                  {/if}
                </span>
              </li>
              <li class="flex items-start gap-2">
                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent)]" aria-hidden="true"></span>
                <span>
                  {isZh
                    ? '专注工作或混音时，一键切入「纯净监听模式」立刻隐藏全部装饰元素'
                    : 'Switch to Pure Monitor Mode in one click whenever you want a distraction-free workspace'}
                </span>
              </li>
            </ul>
          </div>

          <!-- 三位原创旗舰伙伴交互舞台（同心圆角 + 音频光环 + 弹性切换器） -->
          <div class="lg:col-span-5">
            <div
              style:--mascot-halo={activeMascotHalo}
              class="flex w-full flex-col items-center rounded-[var(--r-card)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3 text-center"
            >
              <button
                type="button"
                onclick={toggleMascotMood}
                aria-pressed={mascotHappy}
                class="pressable group flex w-full flex-col items-center rounded-[var(--r-control)] px-2 pt-2 pb-1 text-center"
              >
                <div
                  class="mascot-stage relative flex h-32 w-32 items-center justify-center overflow-hidden rounded-[var(--r-control)]"
                >
                  <!-- 声学同心律动光环（纯 GPU scale + opacity） -->
                  <span class="mascot-halo-ring mascot-halo-ring-1" aria-hidden="true"></span>
                  <span class="mascot-halo-ring mascot-halo-ring-2" aria-hidden="true"></span>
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
                <div class="stable-stack mt-2.5 w-full justify-items-center text-xs font-semibold text-[var(--ink)]">
                  {#each FLAGSHIP_MASCOTS as mascot (mascot.id)}
                    <div
                      class="stable-stack-item"
                      data-active={mascot.id === activeMascotId ? 'true' : 'false'}
                      aria-hidden={mascot.id !== activeMascotId ? 'true' : undefined}
                    >
                      {pickText(mascot.name, siteState.locale)} · {pickText(mascot.role, siteState.locale)}
                    </div>
                  {/each}
                </div>
                <div class="stable-stack mt-1 w-full justify-items-center text-[11px] leading-snug text-[var(--ink-muted)]">
                  {#each FLAGSHIP_MASCOTS as mascot (mascot.id)}
                    <div
                      class="stable-stack-item"
                      data-active={mascot.id === activeMascotId && !mascotHappy ? 'true' : 'false'}
                      aria-hidden={!(mascot.id === activeMascotId && !mascotHappy) ? 'true' : undefined}
                    >
                      {pickText(mascot.idleQuote, siteState.locale)}
                    </div>
                    <div
                      class="stable-stack-item"
                      data-active={mascot.id === activeMascotId && mascotHappy ? 'true' : 'false'}
                      aria-hidden={!(mascot.id === activeMascotId && mascotHappy) ? 'true' : undefined}
                    >
                      {pickText(mascot.happyQuote, siteState.locale)}
                    </div>
                  {/each}
                </div>
              </button>

              <!-- 弹性液态玻璃三角色切换器 -->
              <div class="mt-2.5 w-full">
                <SiteSpringSegment
                  options={mascotOptions}
                  value={activeMascotId}
                  onchange={(id) => selectMascot(id)}
                  role="group"
                  variant="glass"
                  layout="grid"
                  radius="var(--r-control)"
                  accentColor={activeMascotHalo}
                  ariaLabel={isZh ? '切换声学伙伴角色' : 'Switch acoustic companion'}
                  containerClass="w-full grid-cols-3 gap-1 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface)] p-1"
                  itemClass="flex items-center justify-center gap-1.5 rounded-[var(--r-control)] px-2 py-1.5 text-[11px] font-medium"
                >
                  {#snippet item(opt, active)}
                    <img
                      src={getMascotMeta(opt.value).idleSrc}
                      alt={pickText(getMascotMeta(opt.value).name, siteState.locale)}
                      width="320"
                      height="320"
                      loading="lazy"
                      decoding="async"
                      class="relative z-10 h-4 w-4 shrink-0 rounded-full object-cover"
                    />
                    <span
                      class={[
                        'relative z-10 whitespace-nowrap',
                        active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]',
                      ]}
                    >
                      {opt.label}
                    </span>
                  {/snippet}
                </SiteSpringSegment>
              </div>
            </div>
          </div>
        </div>
      </article>
    </div>
  </div>
</section>

<style>
  .led-aura-card {
    border-color: color-mix(in srgb, var(--led-aura) 26%, var(--border));
  }

  .led-top-beam {
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--led-aura) 75%, transparent) 50%,
      transparent 100%
    );
    opacity: 0.72;
    transition: opacity 260ms var(--ease-out);
  }

  .led-rate-badge {
    border-color: color-mix(in srgb, var(--led-aura) 34%, var(--border));
    background-color: color-mix(in srgb, var(--led-aura) 9%, var(--bg-subtle));
    transition:
      border-color 240ms var(--ease-out),
      background-color 240ms var(--ease-out);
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

  .peq-resonance-bead {
    width: 10px;
    height: 10px;
    margin-left: -5px;
    margin-top: -5px;
    border-radius: 9999px;
    background-color: var(--surface);
    border: 2px solid var(--warm);
    box-shadow:
      0 0 0 4px color-mix(in srgb, var(--accent) 26%, transparent),
      0 0 14px var(--accent-ring);
    will-change: transform;
    contain: layout style;
  }

  .mascot-stage {
    background: radial-gradient(
      circle at 50% 48%,
      color-mix(in srgb, var(--mascot-halo) 22%, transparent),
      transparent 72%
    );
  }

  .mascot-halo-ring {
    position: absolute;
    width: 82px;
    height: 82px;
    border-radius: 9999px;
    border: 1.5px solid color-mix(in srgb, var(--mascot-halo) 46%, transparent);
    pointer-events: none;
    will-change: transform, opacity;
    animation: mascot-acoustic-ring 3.2s var(--ease-out) infinite;
  }

  .mascot-halo-ring-2 {
    animation-delay: 1.6s;
  }

  @keyframes mascot-acoustic-ring {
    0% {
      opacity: 0.55;
      transform: scale(0.84);
    }
    100% {
      opacity: 0;
      transform: scale(1.56);
    }
  }

  @keyframes mascot-pop-in {
    0% {
      opacity: 0.25;
      transform: translate3d(0, 6px, 0) scale(0.91);
    }
    70% {
      opacity: 1;
      transform: translate3d(0, -1.5px, 0) scale(1.03);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  .mascot-portrait-pop {
    animation: mascot-pop-in 380ms var(--ease-spring-pop) both;
  }

  .hub-link {
    transition: color 180ms var(--ease-out);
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

    .hub-link,
    .hub-link :global(.hub-link-arrow) {
      transition-duration: 0.01ms;
    }

    .mascot-halo-ring {
      opacity: 0.22;
    }
  }
</style>
