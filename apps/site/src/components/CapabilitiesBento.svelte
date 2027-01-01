<script lang="ts">
import { Cpu, Radio, SlidersHorizontal, Sparkles } from '@lucide/svelte';
import {
  computeCurvePaths,
  PEQ_PREVIEW_PRESETS,
  type PeqBandSpec,
  sampleCurvePoint,
} from '../lib/acoustic-curve';
import { FLAGSHIP_MASCOTS, HARDWARE_INPUTS, pickText } from '../lib/site-data';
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

<section id="features" class="border-t border-[var(--border)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="max-w-[680px]" {@attach scrollReveal({ delayMs: 0 })}>
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
        {isZh ? '为日常桌面监听与深度调音而建' : 'Engineered for daily desk control and deep tuning'}
      </h2>
      <p class="mt-3 text-base text-[var(--ink-secondary)]">
        {#if isZh}
          把五路直切、防削波调音、官方社区预设与低开销桌面陪伴整合进一套统一架构。点击下方交互面板，预览真实硬件工作流。
        {:else}
          Direct hardware switching, anti-clipping parametric EQ, official community presets, and zero-clutter desktop control in one unified architecture.
        {/if}
      </p>
    </div>

    <div class="mt-10 grid grid-cols-1 gap-5 lg:grid-cols-12">
      <!-- Card 1 (7 cols): 实时主控台与五路硬件直切 + 实时 LED 光晕 -->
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
                {isZh ? '实时主控台与五路硬件切源' : 'Live Console & 5-Input Direct Switch'}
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
              直接按输入源一键直切，彻底告别反复按压实体旋钮循环试探；面板指示灯色标与实时采样率徽章同步反馈，并完整保留左右声道互换相位校正与 2.5 kHz 主动分频安全保护。
            {:else}
              Jump straight to any of MM3A's five inputs without cycling the rear knob. Real-time front-panel LED color and sample-rate readback stay in sync with crossover-safe L/R channel swap.
            {/if}
          </p>

          <!-- 三项桌面主控亮点条 -->
          <div class="mt-5 grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5">
              <div class="text-xs font-semibold text-[var(--ink)]">
                {isZh ? '系统音量键联动' : 'OS Volume Keys'}
              </div>
              <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                {isZh ? '键盘直控，纯内存实时调节' : 'Keyboard control, RAM-resident'}
              </div>
            </div>
            <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5">
              <div class="text-xs font-semibold text-[var(--ink)]">
                {isZh ? '开机默认输入源' : 'Power-On Default'}
              </div>
              <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                {isZh ? '5 路输入任选开机即定位' : 'Boot straight to preferred input'}
              </div>
            </div>
            <div class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5">
              <div class="text-xs font-semibold text-[var(--ink)]">
                {isZh ? '左右声道安全互换' : 'Safe L/R Swap'}
              </div>
              <div class="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                {isZh ? '主副箱任摆，严守分频边界' : 'Flexible placement, crossover-safe'}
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
                {isZh ? '120fps 参数均衡与校准' : '120fps Parametric EQ'}
              </h3>
            </div>
            <span class="stable-inline-stack font-metrology shrink-0 justify-items-end whitespace-nowrap text-xs font-medium text-[var(--ink-muted)]">
              <span class="stable-stack-item" data-active="false" aria-hidden="true">
                PRE -4.0 dB
              </span>
              <span class="stable-stack-item" data-active="true">
                PRE {formattedPreGain} dB
              </span>
            </span>
          </div>

          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              v2-full 原生解锁对称 18 段 PEQ 与 0.05 dB 硅片级左右平衡（误差 &lt; 0.00003 dB）；内置 1.43 ms AutoEQ 求解、房间扫频安全护栏与 APO / REW 导入导出，写段前自动压低余量防爆音。
            {:else}
              Unlocks symmetric 18-band PEQ and 0.05 dB silicon-level L/R balance (&lt; 0.00003 dB error) on v2-full, with a 1.43 ms AutoEQ solver, room-sweep safety guard, APO / REW I/O, and anti-pop headroom ducking.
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

      <!-- Card 3 (5 cols): MOONDROP 官方社区直连 & AI 只读听感助手 -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 60 })}
        class="site-card site-card-spotlight flex flex-col justify-between p-6 sm:p-7 lg:col-span-5"
      >
        <div>
          <div class="flex items-center gap-2.5">
            <span
              class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--safe-soft)] text-[var(--safe)]"
            >
              <Sparkles size={18} aria-hidden="true" />
            </span>
            <h3 class="text-lg font-semibold text-[var(--ink)]">
              {isZh ? '水月雨社区直连与 AI 只读助手' : 'MOONDROP Hub & Read-Only AI'}
            </h3>
          </div>
          <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              直接浏览、试听、收藏并一键应用 hub.moondroplab.tech 社区调音与参考频响；支持中国区与国际区账号云同步，并内置多协议只读声学顾问。
            {:else}
              Browse, audition, and apply community PEQ curves directly from hub.moondroplab.tech with CN & Global account sync, plus a strictly read-only acoustic AI advisor.
            {/if}
          </p>
        </div>

        <div class="mt-6 space-y-2.5">
          <div
            class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5"
          >
            <div class="flex items-center justify-between gap-2">
              <span class="font-metrology text-xs font-medium text-[var(--ink)]">
                hub.moondroplab.tech
              </span>
              <span
                class="shrink-0 rounded-full bg-[var(--safe-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--safe)]"
              >
                {isZh ? 'CN / Global 双区' : 'CN & Global Sync'}
              </span>
            </div>
            <p class="mt-1.5 text-xs text-[var(--ink-secondary)]">
              {isZh
                ? '社区沙盒试听退出 100% 无损还原，支持官方参考频响、目标曲线对比与我的调音云端同步。'
                : 'Sandbox audition restores 100% losslessly on exit, with reference FR targets and cloud preset sync.'}
            </p>
          </div>

          <div
            class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5"
          >
            <div class="flex items-center justify-between gap-2">
              <span class="text-xs font-semibold text-[var(--ink)]">
                {isZh ? '云端 / 局域网多协议只读声学顾问' : 'Cloud & LAN Read-Only AI Advisor'}
              </span>
              <span
                class="shrink-0 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] font-medium text-[var(--ink-secondary)]"
              >
                {isZh ? '物理级只读防火墙' : 'Read-Only Firewall'}
              </span>
            </div>
            <p class="mt-1.5 text-xs text-[var(--ink-secondary)]">
              {isZh
                ? '支持自备 OpenAI / Claude / Gemini 或本地局域网模型端点，结合听音场景给出客观调音建议，硬件写入权始终归您手动确认。'
                : 'Bring your own OpenAI, Claude, Gemini, or local LAN model endpoint for objective acoustic advice; hardware writes always require manual confirmation.'}
            </p>
          </div>
        </div>
      </article>

      <!-- Card 4 (7 cols): 全栈原生性能 × 正交双层美学与三位旗舰声学伙伴 -->
      <article
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 130 })}
        class="site-card site-card-spotlight flex flex-col justify-between p-6 sm:p-7 lg:col-span-7"
      >
        <div class="grid grid-cols-1 items-center gap-6 sm:grid-cols-12">
          <div class="sm:col-span-7">
            <div class="flex items-center gap-2.5">
              <span
                class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--sakura-soft)] text-[var(--sakura)]"
              >
                <Cpu size={18} aria-hidden="true" />
              </span>
              <h3 class="text-lg font-semibold text-[var(--ink)]">
                {isZh ? '全栈原生性能与三位声学伙伴' : 'Native Craft & Companion Trio'}
              </h3>
            </div>

            <p class="mt-3 text-sm leading-relaxed text-[var(--ink-secondary)]">
              {#if isZh}
                全栈原生异步底座实测后台仅 0.54% 超低 CPU 占用与 420 ms 冷启建链，响应丝滑不卡顿。明暗外观、双主题、三档原生液态玻璃材质与动效物理彻底独立组合。
              {:else}
                A native async Rust core delivers a verified 0.54% idle CPU footprint and 420 ms cold-start link. Polarity, themes, three-tier native Liquid Glass, and motion physics compose independently.
              {/if}
            </p>

            <ul class="mt-4 space-y-2 text-xs text-[var(--ink-secondary)]">
              <li class="flex items-start gap-2">
                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--sakura)]" aria-hidden="true"></span>
                <span>
                  {#if isZh}
                    内置三位原创声学伙伴：星月·米娅、樱羽·小晴与<span class="whitespace-nowrap">夜航·露娜</span>，支持音频联动姿态与节日剧场
                  {:else}
                    Includes three original companions—Mia, Haru & Luna—with audio-reactive poses and seasonal scenes
                  {/if}
                </span>
              </li>
              <li class="flex items-start gap-2">
                <span class="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent)]" aria-hidden="true"></span>
                <span>
                  {isZh
                    ? '支持本地自定义立绘导入与「纯净监听模式」一键隐藏，绝不打扰专业工作'
                    : 'Supports custom local artwork or one-click Pure Monitor Mode for zero distraction'}
                </span>
              </li>
            </ul>
          </div>

          <!-- 三位原创旗舰伙伴交互舞台（同心圆角 + 音频光环 + 弹性切换器） -->
          <div class="sm:col-span-5">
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

  @media (prefers-reduced-motion: reduce) {
    .led-dot-pulse,
    .mascot-halo-ring,
    .mascot-portrait-pop {
      animation: none;
    }

    .mascot-halo-ring {
      opacity: 0.22;
    }
  }
</style>
