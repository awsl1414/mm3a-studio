<script lang="ts">
import { ArrowDownToLine, ArrowUpRight, Layers } from '@lucide/svelte';
import type { Attachment } from 'svelte/attachments';
import { HERO_METRICS, HERO_PRIMARY_CTA, pickText, RELEASES_URL } from '../lib/site-data';
import {
  prefersReducedMotion,
  SPRING_STAGE,
  type SpringState1D,
  stepSpring1D,
  supportsFinePointer,
} from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import HeroAcousticCanvas from './HeroAcousticCanvas.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

let primaryCtaLabel = $derived(
  pickText(HERO_PRIMARY_CTA[siteState.visitorPlatform], siteState.locale),
);
let isZh = $derived(siteState.locale === 'zh-CN');
let isDark = $derived(siteState.resolvedScheme === 'dark');

let desktopSrc = $derived(
  isDark ? './media/macos-console-dark.webp' : './media/macos-console-light.webp',
);
let androidSrc = $derived(
  isDark ? './media/android-console-dark.webp' : './media/android-console-light.webp',
);
let iosSrc = $derived(isDark ? './media/ios-eq-dark.webp' : './media/ios-eq-light.webp');

// Hero 声场画布指针归一化坐标
let wavePointerX = $state(0.5);
let wavePointerY = $state(0.42);
let wavePointerActive = $state(false);

let heroSectionEl = $state<HTMLElement | null>(null);
let stageSceneEl = $state<HTMLElement | null>(null);
let desktopLayerEl = $state<HTMLElement | null>(null);
let leftPhoneLayerEl = $state<HTMLElement | null>(null);
let rightPhoneLayerEl = $state<HTMLElement | null>(null);
let specularGlintEl = $state<HTMLElement | null>(null);

// 指针进入时缓存 rect，pointermove 零布局读取
let cachedHeroRect: DOMRect | null = null;
let stageRafId = 0;
let stageLastTime = 0;
const tiltXSpring: SpringState1D = { value: 0, velocity: 0 };
const tiltYSpring: SpringState1D = { value: 0, velocity: 0 };
let targetNx = 0;
let targetNy = 0;

function applyStageParallax(nx: number, ny: number) {
  const rotY = nx * 3.4;
  const rotX = -ny * 3.0;
  if (stageSceneEl) {
    stageSceneEl.style.transform = `perspective(1400px) rotateX(${rotX.toFixed(3)}deg) rotateY(${rotY.toFixed(3)}deg)`;
  }
  if (desktopLayerEl) {
    desktopLayerEl.style.transform = `translate3d(${(nx * 5.5).toFixed(2)}px, ${(ny * 3.5).toFixed(2)}px, 0)`;
  }
  if (leftPhoneLayerEl) {
    leftPhoneLayerEl.style.transform = `translate3d(${(nx * 13.5).toFixed(2)}px, ${(ny * 8.5).toFixed(2)}px, 0)`;
  }
  if (rightPhoneLayerEl) {
    rightPhoneLayerEl.style.transform = `translate3d(${(nx * 13.5).toFixed(2)}px, ${(ny * 8.5).toFixed(2)}px, 0)`;
  }
  if (specularGlintEl) {
    const magnitude = Math.min(1, Math.hypot(nx, ny));
    specularGlintEl.style.opacity = (magnitude * 0.55).toFixed(3);
    specularGlintEl.style.transform = `translate3d(${(nx * 90).toFixed(1)}px, ${(ny * 40).toFixed(1)}px, 0)`;
  }
}

function stepStageParallax(now: number) {
  const dt = stageLastTime === 0 ? 1 / 60 : (now - stageLastTime) / 1000;
  stageLastTime = now;

  const doneX = stepSpring1D(tiltXSpring, targetNx, dt, SPRING_STAGE);
  const doneY = stepSpring1D(tiltYSpring, targetNy, dt, SPRING_STAGE);

  applyStageParallax(tiltXSpring.value, tiltYSpring.value);

  if (
    doneX &&
    doneY &&
    Math.abs(tiltXSpring.value - targetNx) < 0.002 &&
    Math.abs(tiltYSpring.value - targetNy) < 0.002 &&
    Math.abs(tiltXSpring.velocity) < 0.01 &&
    Math.abs(tiltYSpring.velocity) < 0.01
  ) {
    tiltXSpring.value = targetNx;
    tiltYSpring.value = targetNy;
    tiltXSpring.velocity = 0;
    tiltYSpring.velocity = 0;
    if (targetNx === 0 && targetNy === 0) {
      if (stageSceneEl) stageSceneEl.style.transform = '';
      if (desktopLayerEl) desktopLayerEl.style.transform = '';
      if (leftPhoneLayerEl) leftPhoneLayerEl.style.transform = '';
      if (rightPhoneLayerEl) rightPhoneLayerEl.style.transform = '';
      if (specularGlintEl) specularGlintEl.style.opacity = '0';
    } else {
      applyStageParallax(targetNx, targetNy);
    }
    stageRafId = 0;
    stageLastTime = 0;
    return;
  }

  stageRafId = window.requestAnimationFrame(stepStageParallax);
}

function kickStageParallax() {
  if (prefersReducedMotion() || !supportsFinePointer()) {
    return;
  }
  if (stageRafId === 0) {
    stageLastTime = 0;
    stageRafId = window.requestAnimationFrame(stepStageParallax);
  }
}

function handleHeroPointerEnter(event: PointerEvent) {
  if (!supportsFinePointer() || event.pointerType !== 'mouse' || !heroSectionEl) {
    return;
  }
  cachedHeroRect = heroSectionEl.getBoundingClientRect();
  wavePointerActive = true;
}

function handleHeroPointerMove(event: PointerEvent) {
  if (!cachedHeroRect || event.pointerType !== 'mouse') {
    return;
  }
  const rx = (event.clientX - cachedHeroRect.left) / Math.max(1, cachedHeroRect.width);
  const ry = (event.clientY - cachedHeroRect.top) / Math.max(1, cachedHeroRect.height);
  const clampedX = Math.max(0, Math.min(1, rx));
  const clampedY = Math.max(0, Math.min(1, ry));

  wavePointerX = clampedX;
  wavePointerY = clampedY;

  targetNx = (clampedX - 0.5) * 2;
  targetNy = (clampedY - 0.5) * 2;
  kickStageParallax();
}

function handleHeroPointerLeave() {
  cachedHeroRect = null;
  wavePointerActive = false;
  targetNx = 0;
  targetNy = 0;
  kickStageParallax();
}

$effect(() => {
  const invalidate = () => {
    if (cachedHeroRect && heroSectionEl) {
      cachedHeroRect = heroSectionEl.getBoundingClientRect();
    }
  };
  window.addEventListener('scroll', invalidate, { passive: true });
  window.addEventListener('resize', invalidate, { passive: true });
  return () => {
    window.removeEventListener('scroll', invalidate);
    window.removeEventListener('resize', invalidate);
    if (stageRafId !== 0) {
      window.cancelAnimationFrame(stageRafId);
      stageRafId = 0;
    }
  };
});
const attachHeroAmbientPointer: Attachment<HTMLElement> = (node) => {
  heroSectionEl = node;
  node.addEventListener('pointerenter', handleHeroPointerEnter);
  node.addEventListener('pointermove', handleHeroPointerMove);
  node.addEventListener('pointerleave', handleHeroPointerLeave);
  return () => {
    node.removeEventListener('pointerenter', handleHeroPointerEnter);
    node.removeEventListener('pointermove', handleHeroPointerMove);
    node.removeEventListener('pointerleave', handleHeroPointerLeave);
    if (heroSectionEl === node) {
      heroSectionEl = null;
    }
  };
};
</script>

<section
  id="top"
  {@attach attachHeroAmbientPointer}
  class="acoustic-backdrop relative overflow-x-clip border-b border-[var(--border)]"
>
  <!-- 实时 VDSF 声学驻波场（离屏与隐藏自动停帧） -->
  <HeroAcousticCanvas
    pointerX={wavePointerX}
    pointerY={wavePointerY}
    pointerActive={wavePointerActive}
  />

  <div
    class="relative z-10 mx-auto max-w-[1200px] px-4 pt-12 pb-14 sm:px-6 sm:pt-16 sm:pb-20 lg:px-8 lg:pt-20"
  >
    <!-- 顶部编辑锁排：五段交错入场编排 -->
    <div class="mx-auto max-w-[780px] text-center">
      <div
        class="hero-stagger mb-6 inline-flex max-w-full items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface-glass)] px-3.5 py-1.5 text-xs font-medium text-[var(--ink-secondary)] shadow-xs backdrop-blur-md"
        style:--hero-delay="0ms"
      >
        <span class="status-pulse relative inline-flex h-2 w-2 shrink-0" aria-hidden="true">
          <span class="status-pulse-ring absolute inset-0 rounded-full bg-[var(--safe)]"></span>
          <span class="relative inline-block h-2 w-2 rounded-full bg-[var(--safe)]"></span>
        </span>
        <span class="font-metrology whitespace-nowrap">MOONDROP MM3A · MD-SP-007</span>
        <span class="hidden text-[var(--border-strong)] sm:inline" aria-hidden="true">/</span>
        <span class="hidden whitespace-nowrap sm:inline">
          {isZh ? '开源跨平台控制与固件平台' : 'Open-Source Control & Firmware Suite'}
        </span>
      </div>

      <h1
        class="hero-stagger mx-auto text-balance text-[2.15rem] leading-[1.14] font-bold tracking-tight text-[var(--ink)] sm:text-[3rem] lg:text-[3.65rem]"
        style:--hero-delay="65ms"
      >
        {#if isZh}
          <span class="inline-block">桌面监听控制</span>与<span class="inline-block">固件进化</span>，<br
            class="hidden sm:inline"
          /><span class="inline-block">一次到位。</span>
        {:else}
          Precision studio control &<br class="hidden sm:inline" /> firmware evolution for MM3A.
        {/if}
      </h1>

      <p
        class="hero-stagger mx-auto mt-5 max-w-[640px] text-base leading-relaxed text-[var(--ink-secondary)] sm:text-lg"
        style:--hero-delay="130ms"
      >
        {#if isZh}
          为 MOONDROP MM3A 打造的跨平台声学监听工作台与固件进化平台。开箱兼容原厂 1.2.5 并保护内置存储寿命，经纯蓝牙无线升级解锁原生系统音量键、五路切源与 18 段参数均衡。
        {:else}
          A cross-platform acoustic studio and custom firmware platform built for MOONDROP MM3A. Protects onboard memory out of the box on stock 1.2.5, and unlocks native OS volume keys, 5-input direct switching, and 18-band PEQ over safe Bluetooth wireless OTA.
        {/if}
      </p>

      <div
        class="hero-stagger mt-8 flex flex-wrap items-center justify-center gap-3"
        style:--hero-delay="195ms"
      >
        <SiteTactileButton href="#download" variant="primary" size="lg" iconMotion="download">
          <ArrowDownToLine size={17} aria-hidden="true" />
          <span>{primaryCtaLabel}</span>
        </SiteTactileButton>

        <SiteTactileButton href="#platforms" variant="secondary" size="lg" iconMotion="lift">
          <Layers size={16} aria-hidden="true" />
          <span>{isZh ? '查看全平台体验' : 'Explore All Platforms'}</span>
        </SiteTactileButton>

        <SiteTactileButton
          href={RELEASES_URL}
          target="_blank"
          rel="noopener noreferrer"
          variant="ghost"
          size="md"
          iconMotion="external"
        >
          <span>GitHub Releases</span>
          <ArrowUpRight size={15} aria-hidden="true" />
        </SiteTactileButton>
      </div>
    </div>

    <!-- 多端实机 3D 分层视差组合舞台（仅 GPU transform，±3.5° 景深倾角 + 移动玻璃镜面高光） -->
    <div class="hero-stagger mt-12 sm:mt-16" style:--hero-delay="260ms">
      <div class="relative mx-auto max-w-[1120px]">
        <div bind:this={stageSceneEl} class="stage-3d-scene will-change-transform">
          <div class="grid grid-cols-2 items-end gap-3.5 lg:grid-cols-12 lg:gap-4">
            <!-- 左侧 Android 移动主控台（单节点响应式，零重复隐藏 img） -->
            <div class="order-2 col-span-1 lg:order-1 lg:col-span-2 lg:mb-2 lg:z-20">
              <div bind:this={leftPhoneLayerEl} class="will-change-transform">
                <div class="device-phone device-phone-android">
                  <img
                    src={androidSrc}
                    alt={isZh ? 'MM3A Studio Android 移动主控台界面' : 'MM3A Studio Android mobile console'}
                    width="720"
                    height="1559"
                    decoding="async"
                    class="block h-auto w-full rounded-[15px] lg:rounded-[18px]"
                  />
                </div>
              </div>
            </div>

            <!-- 中央旗舰 macOS 桌面主控台（中景主舞台 + 镜面反射光扫） -->
            <div class="order-1 col-span-2 lg:order-2 lg:col-span-8 lg:z-10">
              <div bind:this={desktopLayerEl} class="will-change-transform">
                <div class="device-desktop relative overflow-hidden">
                  <span
                    bind:this={specularGlintEl}
                    class="desktop-specular-glint pointer-events-none absolute -inset-12 z-20"
                    aria-hidden="true"
                  ></span>
                  <img
                    src={desktopSrc}
                    alt={isZh ? 'MM3A Studio macOS 桌面端主控台界面，展示五路输入源、主输出音量与声学伙伴' : 'MM3A Studio native macOS desktop console showing 5-input switch, master output, and acoustic companion'}
                    width="1600"
                    height="1023"
                    fetchpriority="high"
                    decoding="async"
                    class="relative z-10 block h-auto w-full rounded-[14px] sm:rounded-[18px]"
                  />
                </div>
              </div>
            </div>

            <!-- 右侧 iOS 18 段参数均衡工作台（前景深层） -->
            <div class="order-3 col-span-1 lg:order-3 lg:col-span-2 lg:mb-2 lg:z-20">
              <div bind:this={rightPhoneLayerEl} class="will-change-transform">
                <div class="device-phone device-phone-ios">
                  <img
                    src={iosSrc}
                    alt={isZh ? 'MM3A Studio iOS 参数均衡调音台界面' : 'MM3A Studio iOS parametric EQ workbench'}
                    width="720"
                    height="1559"
                    decoding="async"
                    class="block h-auto w-full rounded-[15px] lg:rounded-[20px]"
                  />
                </div>
              </div>
            </div>
          </div>
        </div>

        <p class="mt-5 text-center text-xs text-[var(--ink-muted)]">
          {#if isZh}
            浅色 / 深色双版界面实时同步：桌面端主控台（中） · 移动端参数均衡（右） · 移动端主控台（左）
          {:else}
            Adaptive Light & Dark captures: Desktop Studio Console (center), Mobile Parametric EQ (right), Mobile Console (left)
          {/if}
        </p>
      </div>
    </div>

    <!-- 底部四项精密参数基线条（零盒子化卡片，清晰细线分隔） -->
    <div
      class="hero-stagger mt-12 grid grid-cols-2 gap-y-6 border-t border-[var(--border)] pt-8 sm:mt-16 lg:grid-cols-4"
      style:--hero-delay="340ms"
    >
      {#each HERO_METRICS as metric, idx (metric.id)}
        <div
          class={[
            'px-3 sm:px-5',
            idx > 0 ? 'lg:border-l lg:border-[var(--border)]' : '',
            idx % 2 === 1 ? 'border-l border-[var(--border)] lg:border-l' : '',
          ]}
        >
          <div class="font-metrology text-lg font-semibold text-[var(--ink)] sm:text-xl">
            {pickText(metric.value, siteState.locale)}
          </div>
          <div class="mt-1 text-sm font-medium text-[var(--ink)]">
            {pickText(metric.label, siteState.locale)}
          </div>
          <div class="mt-0.5 text-xs text-[var(--ink-muted)]">
            {pickText(metric.detail, siteState.locale)}
          </div>
        </div>
      {/each}
    </div>
  </div>
</section>

<style>
  .status-pulse-ring {
    animation: hero-status-pulse 2.6s var(--ease-out) infinite;
    opacity: 0;
  }

  @keyframes hero-status-pulse {
    0% {
      opacity: 0.72;
      transform: scale(1);
    }
    70%,
    100% {
      opacity: 0;
      transform: scale(2.6);
    }
  }

  .stage-3d-scene {
    transform-style: preserve-3d;
  }

  .device-desktop {
    padding: 6px;
    border-radius: 20px;
    background: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.2),
      rgba(255, 255, 255, 0.04) 40%,
      rgba(16, 19, 26, 0.14)
    );
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-stage);
  }

  .desktop-specular-glint {
    opacity: 0;
    background: radial-gradient(
      360px circle at 50% 35%,
      rgba(255, 255, 255, 0.22),
      rgba(255, 255, 255, 0.04) 44%,
      transparent 72%
    );
    transition: opacity 280ms var(--ease-out);
  }

  .device-phone {
    padding: 6px;
    border-radius: 26px;
    background-color: #161a24;
    border: 1px solid rgba(255, 255, 255, 0.16);
    box-shadow:
      0 28px 54px -18px rgba(0, 0, 0, 0.45),
      inset 0 1px 0 rgba(255, 255, 255, 0.22);
  }

  .device-phone-android {
    border-radius: 22px;
  }

  @media (prefers-reduced-motion: reduce) {
    .status-pulse-ring {
      animation: none;
      display: none;
    }
  }
</style>
