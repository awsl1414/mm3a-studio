/**
 * 官网统一物理动效引擎与 Svelte 5 Attachments 指令集：
 * - 240Hz 固定子步阻尼谐振弹簧求解器（无第三方依赖，帧率无关）；
 * - 磁吸聚光按钮 Attachment（pointerenter 缓存 rect，零 layout thrashing，附点击声波涟漪）；
 * - 光学玻璃聚光卡片 Attachment（边界高光与内层微光跟随指针）；
 * - 滚动交错入场 Attachment（纯 GPU compositor transform + opacity，完整响应 reduced-motion）。
 */
import type { Attachment } from 'svelte/attachments';

export interface SpringConfig {
  stiffness: number;
  damping: number;
}

export interface SpringState1D {
  value: number;
  velocity: number;
}

export const SPRING_PILL: SpringConfig = { stiffness: 320, damping: 22 };
export const SPRING_SIZE: SpringConfig = { stiffness: 350, damping: 27 };
export const SPRING_PRESS: SpringConfig = { stiffness: 460, damping: 22 };
export const SPRING_MAGNET: SpringConfig = { stiffness: 270, damping: 20 };
export const SPRING_STAGE: SpringConfig = { stiffness: 150, damping: 22 };
export const SPRING_CURVE: SpringConfig = { stiffness: 240, damping: 23 };

const FIXED_SUBSTEP = 1 / 240;
const MAX_FRAME_DT = 0.05;

export interface OffsetRectBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * 相对容器的布局几何测量（offset 坐标系完全免疫祖先 transform: scale）。
 */
export function measureOffsetBox(el: HTMLElement, container: HTMLElement): OffsetRectBox | null {
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  if (w <= 0 || h <= 0) {
    return null;
  }
  let x = 0;
  let y = 0;
  let cur: HTMLElement | null = el;
  let reached = false;
  while (cur) {
    if (cur === container) {
      reached = true;
      break;
    }
    x += cur.offsetLeft;
    y += cur.offsetTop;
    const parent = cur.offsetParent as HTMLElement | null;
    if (!parent) {
      break;
    }
    if (parent !== container) {
      x += parent.clientLeft;
      y += parent.clientTop;
    }
    cur = parent;
  }
  if (reached) {
    return { x, y, w, h };
  }
  const trackRect = container.getBoundingClientRect();
  const scaleX = container.offsetWidth > 0 ? trackRect.width / container.offsetWidth : 1;
  const scaleY = container.offsetHeight > 0 ? trackRect.height / container.offsetHeight : 1;
  const r = el.getBoundingClientRect();
  return {
    x: (r.left - trackRect.left) / (scaleX || 1) - container.clientLeft,
    y: (r.top - trackRect.top) / (scaleY || 1) - container.clientTop,
    w: r.width / (scaleX || 1),
    h: r.height / (scaleY || 1),
  };
}

export function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || !window.matchMedia) {
    return false;
  }
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export function supportsFinePointer(): boolean {
  if (typeof window === 'undefined' || !window.matchMedia) {
    return false;
  }
  return window.matchMedia('(hover: hover) and (pointer: fine)').matches;
}

/**
 * 240Hz 固定子步推进单轴阻尼弹簧，确保高刷与 60Hz 屏幕拥有完全一致的弹性过冲与收敛时长。
 */
export function stepSpring1D(
  state: SpringState1D,
  target: number,
  dtSeconds: number,
  config: SpringConfig,
): boolean {
  const clamped = Math.min(Math.max(dtSeconds, 0), MAX_FRAME_DT);
  let remaining = clamped;
  while (remaining > 0) {
    const step = Math.min(remaining, FIXED_SUBSTEP);
    const displacement = state.value - target;
    const accel = -config.stiffness * displacement - config.damping * state.velocity;
    state.velocity += accel * step;
    state.value += state.velocity * step;
    remaining -= step;
  }

  return Math.abs(state.value - target) < 0.08 && Math.abs(state.velocity) < 0.6;
}

export type RippleTone = 'accent' | 'neutral' | 'glass';

/**
 * 在交互按钮内部从点击坐标扩散一圈声波光学涟漪（纯 GPU transform + opacity，含 strict containment）。
 */
export function spawnAcousticRipple(
  host: HTMLElement,
  clientX: number | null,
  clientY: number | null,
  tone: RippleTone = 'accent',
): void {
  if (prefersReducedMotion()) {
    return;
  }

  let layer = host.querySelector<HTMLElement>(':scope > .site-ripple-layer');
  if (!layer) {
    layer = document.createElement('span');
    layer.className = 'site-ripple-layer';
    layer.setAttribute('aria-hidden', 'true');
    host.appendChild(layer);
  }

  const rect = host.getBoundingClientRect();
  const relX = clientX !== null ? clientX - rect.left : rect.width * 0.5;
  const relY = clientY !== null ? clientY - rect.top : rect.height * 0.5;
  const maxDistX = Math.max(relX, rect.width - relX);
  const maxDistY = Math.max(relY, rect.height - relY);
  const diameter = Math.max(44, Math.hypot(maxDistX, maxDistY) * 2.15);

  const ring = document.createElement('span');
  ring.className = `site-ripple-ring site-ripple-${tone}`;
  ring.style.width = `${diameter.toFixed(1)}px`;
  ring.style.height = `${diameter.toFixed(1)}px`;
  ring.style.left = `${relX.toFixed(1)}px`;
  ring.style.top = `${relY.toFixed(1)}px`;
  ring.dataset.rippleActive = 'true';
  layer.appendChild(ring);

  let cleaned = false;
  const cleanup = () => {
    if (cleaned) {
      return;
    }
    cleaned = true;
    ring.remove();
  };

  ring.addEventListener('animationend', cleanup, { once: true });
  window.setTimeout(cleanup, 760);
}

export interface MagneticButtonOptions {
  maxOffset?: number;
  strength?: number;
  ripple?: boolean;
  rippleTone?: RippleTone;
  disabled?: boolean;
}

/**
 * 磁吸聚光按钮 Attachment：
 * - pointerenter 时缓存 bounding rect，pointermove 零布局读取；
 * - 细指针桌面端驱动 ±4.5px 阻尼磁吸位移与聚光坐标（--btn-mx / --btn-my）；
 * - 按压触发明显缩压（0.955）与释放弹性回弹，并生成点击原点的声波扩散涟漪。
 */
export function magneticButton(options: MagneticButtonOptions = {}): Attachment<HTMLElement> {
  const maxOffset = options.maxOffset ?? 4.5;
  const strength = options.strength ?? 0.24;
  const ripple = options.ripple ?? true;
  const rippleTone = options.rippleTone ?? 'accent';
  const disabled = options.disabled ?? false;

  return (node) => {
    if (disabled) {
      node.style.transform = '';
      return;
    }

    let cachedRect: DOMRect | null = null;
    let hovered = false;
    let pressed = false;
    let rafId = 0;
    let lastTime = 0;

    const sx: SpringState1D = { value: 0, velocity: 0 };
    const sy: SpringState1D = { value: 0, velocity: 0 };
    const scaleSpring: SpringState1D = { value: 1, velocity: 0 };

    let targetX = 0;
    let targetY = 0;
    let targetScale = 1;

    const applyTransform = () => {
      const isAtRest =
        Math.abs(sx.value) < 0.04 &&
        Math.abs(sy.value) < 0.04 &&
        Math.abs(scaleSpring.value - 1) < 0.001;

      if (isAtRest && !hovered && !pressed) {
        node.style.transform = '';
        return;
      }

      node.style.transform = `translate3d(${sx.value.toFixed(2)}px, ${sy.value.toFixed(2)}px, 0) scale(${scaleSpring.value.toFixed(4)})`;
    };

    const step = (now: number) => {
      const dt = lastTime === 0 ? 1 / 60 : (now - lastTime) / 1000;
      lastTime = now;

      const settledX = stepSpring1D(sx, targetX, dt, SPRING_MAGNET);
      const settledY = stepSpring1D(sy, targetY, dt, SPRING_MAGNET);
      const settledS = stepSpring1D(scaleSpring, targetScale, dt, SPRING_PRESS);

      applyTransform();

      if (
        settledX &&
        settledY &&
        settledS &&
        Math.abs(scaleSpring.value - targetScale) < 0.0015 &&
        Math.abs(scaleSpring.velocity) < 0.015
      ) {
        sx.value = targetX;
        sy.value = targetY;
        scaleSpring.value = targetScale;
        sx.velocity = 0;
        sy.velocity = 0;
        scaleSpring.velocity = 0;
        applyTransform();
        rafId = 0;
        lastTime = 0;
        return;
      }

      rafId = window.requestAnimationFrame(step);
    };

    const kick = () => {
      if (prefersReducedMotion()) {
        return;
      }
      if (rafId === 0) {
        lastTime = 0;
        rafId = window.requestAnimationFrame(step);
      }
    };

    let windowListening = false;

    const invalidateRect = () => {
      if (hovered) {
        cachedRect = node.getBoundingClientRect();
      }
    };

    const bindWindowListeners = () => {
      if (windowListening) {
        return;
      }
      windowListening = true;
      window.addEventListener('scroll', invalidateRect, { passive: true });
      window.addEventListener('resize', invalidateRect, { passive: true });
    };

    const unbindWindowListeners = () => {
      if (!windowListening) {
        return;
      }
      windowListening = false;
      window.removeEventListener('scroll', invalidateRect);
      window.removeEventListener('resize', invalidateRect);
    };

    const handlePointerEnter = (event: PointerEvent) => {
      if (!supportsFinePointer() || event.pointerType !== 'mouse') {
        return;
      }
      hovered = true;
      cachedRect = node.getBoundingClientRect();
      node.dataset.btnHover = 'true';
      bindWindowListeners();
    };

    const handlePointerMove = (event: PointerEvent) => {
      if (!hovered || !cachedRect || event.pointerType !== 'mouse') {
        return;
      }
      const relX = event.clientX - cachedRect.left;
      const relY = event.clientY - cachedRect.top;
      node.style.setProperty('--btn-mx', `${relX.toFixed(1)}px`);
      node.style.setProperty('--btn-my', `${relY.toFixed(1)}px`);

      if (prefersReducedMotion()) {
        return;
      }

      const dx = (relX - cachedRect.width * 0.5) * strength;
      const dy = (relY - cachedRect.height * 0.5) * strength;
      targetX = Math.max(-maxOffset, Math.min(maxOffset, dx));
      targetY = Math.max(-maxOffset, Math.min(maxOffset, dy));
      kick();
    };

    const handlePointerLeave = () => {
      hovered = false;
      pressed = false;
      cachedRect = null;
      unbindWindowListeners();
      delete node.dataset.btnHover;
      delete node.dataset.btnPressed;
      targetX = 0;
      targetY = 0;
      targetScale = 1;
      kick();
    };

    const handlePointerDown = (event: PointerEvent) => {
      if (event.button > 0) {
        return;
      }
      pressed = true;
      node.dataset.btnPressed = 'true';
      if (!prefersReducedMotion()) {
        targetScale = 0.955;
        kick();
      }
      if (ripple) {
        spawnAcousticRipple(node, event.clientX, event.clientY, rippleTone);
      }
    };

    const handlePointerUp = () => {
      if (!pressed) {
        return;
      }
      pressed = false;
      delete node.dataset.btnPressed;
      if (!prefersReducedMotion()) {
        targetScale = 1;
        scaleSpring.velocity = Math.max(scaleSpring.velocity, 0.85);
        kick();
      }
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Enter' && event.key !== ' ') {
        return;
      }
      if (ripple) {
        spawnAcousticRipple(node, null, null, rippleTone);
      }
      if (!prefersReducedMotion()) {
        scaleSpring.value = 0.96;
        scaleSpring.velocity = 0.75;
        targetScale = 1;
        kick();
      }
    };

    node.addEventListener('pointerenter', handlePointerEnter);
    node.addEventListener('pointermove', handlePointerMove);
    node.addEventListener('pointerleave', handlePointerLeave);
    node.addEventListener('pointercancel', handlePointerLeave);
    node.addEventListener('pointerdown', handlePointerDown);
    node.addEventListener('pointerup', handlePointerUp);
    node.addEventListener('keydown', handleKeyDown);

    return () => {
      if (rafId !== 0) {
        window.cancelAnimationFrame(rafId);
      }
      unbindWindowListeners();
      node.removeEventListener('pointerenter', handlePointerEnter);
      node.removeEventListener('pointermove', handlePointerMove);
      node.removeEventListener('pointerleave', handlePointerLeave);
      node.removeEventListener('pointercancel', handlePointerLeave);
      node.removeEventListener('pointerdown', handlePointerDown);
      node.removeEventListener('pointerup', handlePointerUp);
      node.removeEventListener('keydown', handleKeyDown);
      node.style.transform = '';
    };
  };
}

/**
 * 光学玻璃聚光卡片 Attachment：pointerenter 缓存 rect，更新 --card-mx / --card-my 供边界与内层微光消费。
 */
export const spotlightCard: Attachment<HTMLElement> = (node) => {
  if (!supportsFinePointer()) {
    return;
  }

  let cachedRect: DOMRect | null = null;
  let active = false;
  let windowListening = false;

  const invalidateRect = () => {
    if (active) {
      cachedRect = node.getBoundingClientRect();
    }
  };

  const bindWindowListeners = () => {
    if (windowListening) {
      return;
    }
    windowListening = true;
    window.addEventListener('scroll', invalidateRect, { passive: true });
    window.addEventListener('resize', invalidateRect, { passive: true });
  };

  const unbindWindowListeners = () => {
    if (!windowListening) {
      return;
    }
    windowListening = false;
    window.removeEventListener('scroll', invalidateRect);
    window.removeEventListener('resize', invalidateRect);
  };

  const handleEnter = (event: PointerEvent) => {
    if (!supportsFinePointer() || event.pointerType !== 'mouse') {
      return;
    }
    active = true;
    cachedRect = node.getBoundingClientRect();
    node.dataset.spotlightActive = 'true';
    bindWindowListeners();
  };

  const handleMove = (event: PointerEvent) => {
    if (!active || !cachedRect || event.pointerType !== 'mouse') {
      return;
    }
    const x = event.clientX - cachedRect.left;
    const y = event.clientY - cachedRect.top;
    node.style.setProperty('--card-mx', `${x.toFixed(1)}px`);
    node.style.setProperty('--card-my', `${y.toFixed(1)}px`);
  };

  const handleLeave = () => {
    active = false;
    cachedRect = null;
    unbindWindowListeners();
    delete node.dataset.spotlightActive;
  };

  node.addEventListener('pointerenter', handleEnter);
  node.addEventListener('pointermove', handleMove);
  node.addEventListener('pointerleave', handleLeave);
  node.addEventListener('pointercancel', handleLeave);

  return () => {
    unbindWindowListeners();
    node.removeEventListener('pointerenter', handleEnter);
    node.removeEventListener('pointermove', handleMove);
    node.removeEventListener('pointerleave', handleLeave);
    node.removeEventListener('pointercancel', handleLeave);
  };
};

export interface ScrollRevealOptions {
  delayMs?: number;
}

const fastDomReads: Array<() => void> = [];
const fastDomWrites: Array<() => void> = [];
let fastDomRaf = 0;

function flushFastDom() {
  fastDomRaf = 0;
  const reads = fastDomReads.splice(0);
  const writes = fastDomWrites.splice(0);
  for (const fn of reads) {
    fn();
  }
  for (const fn of writes) {
    fn();
  }
}

/**
 * 批量先读后写调度器（FastDOM）：把同帧内所有组件的几何测量集中到单次布局读取，
 * 随后统一写入样式，消除多实例挂载时的连续强制同步回流（保持 TBT = 0 ms）。
 */
export function scheduleFastDom(read: () => void, write: () => void): () => void {
  let cancelled = false;
  const guardedRead = () => {
    if (!cancelled) read();
  };
  const guardedWrite = () => {
    if (!cancelled) write();
  };
  fastDomReads.push(guardedRead);
  fastDomWrites.push(guardedWrite);
  if (fastDomRaf === 0 && typeof window !== 'undefined') {
    fastDomRaf = window.requestAnimationFrame(flushFastDom);
  }
  return () => {
    cancelled = true;
  };
}

let sharedRevealObserver: IntersectionObserver | null = null;
const pendingRevealNodes = new Set<HTMLElement>();
let revealBatchRaf = 0;

function getRevealObserver(): IntersectionObserver | null {
  if (typeof window === 'undefined' || !('IntersectionObserver' in window)) {
    return null;
  }
  if (!sharedRevealObserver) {
    sharedRevealObserver = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            const target = entry.target as HTMLElement;
            target.dataset.reveal = 'visible';
            sharedRevealObserver?.unobserve(target);
          }
        }
      },
      {
        threshold: 0.05,
        rootMargin: '0px 0px -4% 0px',
      },
    );
  }
  return sharedRevealObserver;
}

function flushPendingReveals() {
  revealBatchRaf = 0;
  const observer = getRevealObserver();
  if (!observer || pendingRevealNodes.size === 0) {
    pendingRevealNodes.clear();
    return;
  }
  const thresholdY = window.innerHeight * 0.94;
  // 批量先读后写，彻底消除首屏挂载阶段 25+ 次写后读强制同步回流（TBT = 0 ms）
  const visibleNodes: HTMLElement[] = [];
  const hiddenNodes: HTMLElement[] = [];
  for (const node of pendingRevealNodes) {
    if (!node.isConnected) continue;
    const rect = node.getBoundingClientRect();
    if (rect.top < thresholdY && rect.bottom > 0) {
      visibleNodes.push(node);
    } else {
      hiddenNodes.push(node);
    }
  }
  pendingRevealNodes.clear();

  for (const node of visibleNodes) {
    node.dataset.reveal = 'visible';
  }
  for (const node of hiddenNodes) {
    node.dataset.reveal = 'hidden';
    observer.observe(node);
  }
}

/**
 * 轻量交错入场 Attachment：纯 GPU translate3d + opacity，单次触发零闪烁，首屏内元素立即显现。
 */
export function scrollReveal(options: ScrollRevealOptions = {}): Attachment<HTMLElement> {
  const delayMs = options.delayMs ?? 0;

  return (node) => {
    node.style.setProperty('--reveal-delay', `${delayMs}ms`);

    if (prefersReducedMotion() || typeof window === 'undefined') {
      node.dataset.reveal = 'visible';
      return;
    }

    const observer = getRevealObserver();
    if (!observer) {
      node.dataset.reveal = 'visible';
      return;
    }

    pendingRevealNodes.add(node);
    if (revealBatchRaf === 0) {
      revealBatchRaf = window.requestAnimationFrame(flushPendingReveals);
    }

    return () => {
      pendingRevealNodes.delete(node);
      observer.unobserve(node);
    };
  };
}
