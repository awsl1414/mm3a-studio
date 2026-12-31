<script lang="ts">
import { prefersReducedMotion } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';

interface Props {
  pointerX?: number;
  pointerY?: number;
  pointerActive?: boolean;
}

let { pointerX = 0.5, pointerY = 0.42, pointerActive = false }: Props = $props();

let canvasEl = $state<HTMLCanvasElement | null>(null);
let isDark = $derived(siteState.resolvedScheme === 'dark');

// 静态波形层参数（模拟 MM3A 双分频主谐波与高次泛音）
interface WaveLayer {
  freq: number;
  speed: number;
  ampRatio: number;
  yOffsetRatio: number;
  phase: number;
  lineWidth: number;
  lightStroke: string;
  darkStroke: string;
  lightFill: string;
  darkFill: string;
}

const WAVE_LAYERS: readonly WaveLayer[] = [
  {
    freq: 1.55,
    speed: 0.52,
    ampRatio: 0.085,
    yOffsetRatio: 0.44,
    phase: 0.2,
    lineWidth: 1.6,
    lightStroke: 'rgba(0, 98, 209, 0.22)',
    darkStroke: 'rgba(240, 168, 58, 0.28)',
    lightFill: 'rgba(0, 98, 209, 0.045)',
    darkFill: 'rgba(240, 168, 58, 0.055)',
  },
  {
    freq: 2.35,
    speed: -0.38,
    ampRatio: 0.062,
    yOffsetRatio: 0.5,
    phase: 1.7,
    lineWidth: 1.35,
    lightStroke: 'rgba(200, 71, 24, 0.17)',
    darkStroke: 'rgba(88, 190, 255, 0.24)',
    lightFill: 'rgba(200, 71, 24, 0.03)',
    darkFill: 'rgba(88, 190, 255, 0.045)',
  },
  {
    freq: 3.1,
    speed: 0.68,
    ampRatio: 0.044,
    yOffsetRatio: 0.56,
    phase: 3.1,
    lineWidth: 1.15,
    lightStroke: 'rgba(14, 165, 233, 0.18)',
    darkStroke: 'rgba(240, 168, 58, 0.16)',
    lightFill: 'rgba(14, 165, 233, 0.02)',
    darkFill: 'rgba(240, 168, 58, 0.02)',
  },
  {
    freq: 4.2,
    speed: -0.82,
    ampRatio: 0.028,
    yOffsetRatio: 0.47,
    phase: 4.4,
    lineWidth: 1,
    lightStroke: 'rgba(0, 98, 209, 0.11)',
    darkStroke: 'rgba(129, 140, 248, 0.18)',
    lightFill: 'rgba(0, 98, 209, 0.0)',
    darkFill: 'rgba(129, 140, 248, 0.0)',
  },
  {
    freq: 0.95,
    speed: 0.26,
    ampRatio: 0.105,
    yOffsetRatio: 0.53,
    phase: 5.5,
    lineWidth: 1.1,
    lightStroke: 'rgba(16, 19, 26, 0.07)',
    darkStroke: 'rgba(255, 255, 255, 0.08)',
    lightFill: 'rgba(0, 98, 209, 0.015)',
    darkFill: 'rgba(88, 190, 255, 0.02)',
  },
];

// 指针交互目标通过闭包同步到单一 rAF 循环，避免 prop 变化反复重建 Observer
let targetPx = 0.5;
let targetPy = 0.42;
let targetActive = 0;
let currentDark = false;
let redrawStaticFrame: (() => void) | null = null;

$effect(() => {
  targetPx = pointerX;
  targetPy = pointerY;
  targetActive = pointerActive ? 1 : 0;
  currentDark = isDark;
  if (prefersReducedMotion()) {
    redrawStaticFrame?.();
  }
});

$effect(() => {
  const canvas = canvasEl;
  if (!canvas) {
    return;
  }
  const ctx = canvas.getContext('2d', { alpha: true });
  if (!ctx) {
    return;
  }

  let width = 0;
  let height = 0;
  let dpr = 1;
  let rafId = 0;
  let phaseTime = 0;
  let lastNow = 0;
  let isVisible = true;
  let isTabVisible = typeof document === 'undefined' ? true : !document.hidden;
  let tickCount = 0;

  let smoothPx = 0.5;
  let smoothPy = 0.42;
  let smoothIntensity = 0;

  const resize = () => {
    const parent = canvas.parentElement;
    if (!parent) {
      return;
    }
    const rect = parent.getBoundingClientRect();
    width = Math.max(1, Math.round(rect.width));
    height = Math.max(1, Math.round(rect.height));
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  };

  const evaluateWaveY = (layer: WaveLayer, nx: number, t: number): number => {
    const baseY = height * layer.yOffsetRatio;
    const edgeEnvelope = Math.sin(nx * Math.PI);
    const dx = nx - smoothPx;
    const pointerGaussian = Math.exp(-(dx * dx) / 0.032) * smoothIntensity;
    const verticalBias = (smoothPy - 0.5) * 26 * pointerGaussian;

    const carrier = Math.sin(nx * Math.PI * 2 * layer.freq + t * layer.speed + layer.phase);
    const harmonic =
      Math.sin(nx * Math.PI * 2 * (layer.freq * 1.92) - t * layer.speed * 1.35 + layer.phase) *
      0.34;
    const amplitude = height * layer.ampRatio * (1 + pointerGaussian * 0.68);
    return baseY + (carrier + harmonic) * amplitude * edgeEnvelope + verticalBias;
  };

  const drawFrame = (t: number) => {
    if (width <= 1 || height <= 1) {
      return;
    }
    ctx.clearRect(0, 0, width, height);

    const stepCount = width < 640 ? 64 : 112;
    const dark = currentDark;

    for (let li = 0; li < WAVE_LAYERS.length; li++) {
      const layer = WAVE_LAYERS[li];
      const stroke = dark ? layer.darkStroke : layer.lightStroke;
      const fill = dark ? layer.darkFill : layer.lightFill;

      ctx.beginPath();
      for (let i = 0; i <= stepCount; i++) {
        const nx = i / stepCount;
        const x = nx * width;
        const y = evaluateWaveY(layer, nx, t);
        if (i === 0) {
          ctx.moveTo(x, y);
        } else {
          ctx.lineTo(x, y);
        }
      }

      ctx.strokeStyle = stroke;
      ctx.lineWidth = layer.lineWidth;
      ctx.stroke();

      if (li < 3) {
        const baselineY = height * layer.yOffsetRatio + height * 0.14;
        ctx.lineTo(width, baselineY);
        ctx.lineTo(0, baselineY);
        ctx.closePath();
        ctx.fillStyle = fill;
        ctx.fill();
      }
    }

    // 沿主谐波缓慢滑移的 3 枚声学驻波共振点
    const primary = WAVE_LAYERS[0];
    const dotColor = dark ? 'rgba(240, 168, 58, 0.72)' : 'rgba(0, 98, 209, 0.52)';
    const dotHalo = dark ? 'rgba(240, 168, 58, 0.2)' : 'rgba(0, 98, 209, 0.14)';
    for (let d = 0; d < 3; d++) {
      const nx = ((0.18 + d * 0.31 + t * 0.018) % 0.88) + 0.06;
      const x = nx * width;
      const y = evaluateWaveY(primary, nx, t);
      ctx.beginPath();
      ctx.arc(x, y, 7, 0, Math.PI * 2);
      ctx.fillStyle = dotHalo;
      ctx.fill();
      ctx.beginPath();
      ctx.arc(x, y, 2.3, 0, Math.PI * 2);
      ctx.fillStyle = dotColor;
      ctx.fill();
    }

    // 指针靠近时的柔和声场谐振微光
    if (smoothIntensity > 0.02) {
      const gx = smoothPx * width;
      const gy = evaluateWaveY(primary, smoothPx, t);
      const grad = ctx.createRadialGradient(gx, gy, 0, gx, gy, 96);
      if (dark) {
        grad.addColorStop(0, `rgba(240, 168, 58, ${(0.22 * smoothIntensity).toFixed(3)})`);
        grad.addColorStop(0.5, `rgba(88, 190, 255, ${(0.08 * smoothIntensity).toFixed(3)})`);
        grad.addColorStop(1, 'rgba(0, 0, 0, 0)');
      } else {
        grad.addColorStop(0, `rgba(0, 98, 209, ${(0.14 * smoothIntensity).toFixed(3)})`);
        grad.addColorStop(0.5, `rgba(200, 71, 24, ${(0.05 * smoothIntensity).toFixed(3)})`);
        grad.addColorStop(1, 'rgba(255, 255, 255, 0)');
      }
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(gx, gy, 96, 0, Math.PI * 2);
      ctx.fill();
    }
  };

  const stopLoop = () => {
    if (rafId !== 0) {
      window.cancelAnimationFrame(rafId);
      rafId = 0;
    }
    lastNow = 0;
    canvas.dataset.canvasRunning = 'false';
  };

  const frame = (now: number) => {
    if (!isVisible || !isTabVisible) {
      stopLoop();
      return;
    }
    const dt = lastNow === 0 ? 1 / 60 : Math.min((now - lastNow) / 1000, 0.05);
    lastNow = now;
    phaseTime += dt;
    tickCount += 1;
    canvas.dataset.canvasTicks = String(tickCount);

    const lerp = 1 - Math.exp(-dt * 7.5);
    smoothPx += (targetPx - smoothPx) * lerp;
    smoothPy += (targetPy - smoothPy) * lerp;
    smoothIntensity += (targetActive - smoothIntensity) * lerp;

    drawFrame(phaseTime);
    rafId = window.requestAnimationFrame(frame);
  };

  const startLoop = () => {
    if (prefersReducedMotion()) {
      canvas.dataset.canvasRunning = 'false';
      drawFrame(1.2);
      return;
    }
    if (rafId === 0 && isVisible && isTabVisible) {
      canvas.dataset.canvasRunning = 'true';
      lastNow = 0;
      rafId = window.requestAnimationFrame(frame);
    }
  };

  resize();
  drawFrame(1.2);
  redrawStaticFrame = () => drawFrame(phaseTime || 1.2);

  const ro = new ResizeObserver(() => {
    resize();
    drawFrame(phaseTime || 1.2);
  });
  if (canvas.parentElement) {
    ro.observe(canvas.parentElement);
  }

  let io: IntersectionObserver | null = null;
  if ('IntersectionObserver' in window) {
    io = new IntersectionObserver(
      (entries) => {
        const visible = entries.some((entry) => entry.isIntersecting);
        isVisible = visible;
        if (visible && isTabVisible) {
          startLoop();
        } else {
          stopLoop();
        }
      },
      { threshold: 0.01 },
    );
    io.observe(canvas);
  }

  const handleVisibility = () => {
    isTabVisible = !document.hidden;
    if (isTabVisible && isVisible) {
      startLoop();
    } else {
      stopLoop();
    }
  };
  document.addEventListener('visibilitychange', handleVisibility);

  const mql = window.matchMedia('(prefers-reduced-motion: reduce)');
  const handleReducedChange = () => {
    if (mql.matches) {
      stopLoop();
      drawFrame(1.2);
    } else if (isVisible && isTabVisible) {
      startLoop();
    }
  };
  mql.addEventListener('change', handleReducedChange);

  startLoop();

  return () => {
    redrawStaticFrame = null;
    stopLoop();
    ro.disconnect();
    io?.disconnect();
    document.removeEventListener('visibilitychange', handleVisibility);
    mql.removeEventListener('change', handleReducedChange);
  };
});
</script>

<canvas
  bind:this={canvasEl}
  aria-hidden="true"
  data-canvas-running="false"
  data-canvas-ticks="0"
  class="hero-acoustic-canvas pointer-events-none absolute inset-0 h-full w-full"
></canvas>

<style>
  .hero-acoustic-canvas {
    -webkit-mask-image: radial-gradient(
      92% 82% at 50% 44%,
      rgba(0, 0, 0, 1) 42%,
      rgba(0, 0, 0, 0.55) 74%,
      transparent 100%
    );
    mask-image: radial-gradient(
      92% 82% at 50% 44%,
      rgba(0, 0, 0, 1) 42%,
      rgba(0, 0, 0, 0.55) 74%,
      transparent 100%
    );
  }
</style>
