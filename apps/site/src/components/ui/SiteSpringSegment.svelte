<script lang="ts" generics="T extends string = string">
import type { Snippet } from 'svelte';
import type { Attachment } from 'svelte/attachments';
import { resolveRovingKeyIndex } from '../../lib/roving-focus';
import {
  measureOffsetBox,
  prefersReducedMotion,
  type OffsetRectBox as RectBox,
  SPRING_PILL,
  SPRING_PRESS,
  SPRING_SIZE,
  type SpringState1D,
  scheduleFastDom,
  spawnAcousticRipple,
  stepSpring1D,
  supportsFinePointer,
} from '../../lib/site-motion';

export interface SpringSegmentOption<V extends string = string> {
  value: V;
  label: string;
  href?: string;
  ariaLabel?: string;
  title?: string;
  disabled?: boolean;
}

interface Props<V extends string> {
  options: readonly SpringSegmentOption<V>[];
  value: V;
  onchange?: (value: V) => void;
  ariaLabel: string;
  role?: 'tablist' | 'radiogroup' | 'group' | 'navigation';
  variant?: 'glass' | 'accent' | 'card' | 'nav' | 'compact';
  layout?: 'row' | 'grid' | 'stack';
  containerClass?: string;
  itemClass?: string;
  pillClass?: string;
  radius?: string;
  accentColor?: string;
  idPrefix?: string;
  controlsId?: string;
  item?: Snippet<[option: SpringSegmentOption<V>, active: boolean, index: number]>;
}

let {
  options,
  value,
  onchange,
  ariaLabel,
  role = 'group',
  variant = 'glass',
  layout = 'row',
  containerClass = '',
  itemClass = '',
  pillClass = '',
  radius = '',
  accentColor = '',
  idPrefix = undefined,
  controlsId = undefined,
  item,
}: Props<T> = $props();

let resolvedRadius = $derived(
  radius || (variant === 'card' ? 'var(--r-control)' : 'var(--r-pill)'),
);

let trackEl = $state<HTMLElement | null>(null);
let pillEl = $state<HTMLElement | null>(null);
let ghostEl = $state<HTMLElement | null>(null);

const itemMap = new Map<number, HTMLElement>();

// 弹簧物理内部状态放在非响应式变量中；rAF 期间零 width/height/layout 写入，仅更新 GPU transform
let initializedSnap = false;
let rafId = 0;
let lastFrameTime = 0;

const sx: SpringState1D = { value: 0, velocity: 0 };
const sy: SpringState1D = { value: 0, velocity: 0 };
const sw: SpringState1D = { value: 0, velocity: 0 };
const sh: SpringState1D = { value: 0, velocity: 0 };
const sp: SpringState1D = { value: 1, velocity: 0 };

// 仅在目标变更或 Resize 时写入一次物理基尺寸，飞行中全程使用 transform scaleX/scaleY
let layoutBaseW = 1;
let layoutBaseH = 1;
let targetBox: RectBox = { x: 0, y: 0, w: 0, h: 0 };
let targetPress = 1;

// 缓存各选项相对轨道布局几何（offset 坐标系完全免疫祖先 transform: scale）
let cachedBoxes: Array<RectBox | null> = [];
let lastMeasuredTrackW = 0;
let lastMeasuredTrackH = 0;

function measureAllBoxes() {
  if (!trackEl) {
    cachedBoxes = [];
    lastMeasuredTrackW = 0;
    lastMeasuredTrackH = 0;
    return;
  }
  lastMeasuredTrackW = trackEl.offsetWidth;
  lastMeasuredTrackH = trackEl.offsetHeight;
  const next: Array<RectBox | null> = [];
  for (let i = 0; i < options.length; i++) {
    const el = itemMap.get(i);
    if (!el) {
      next.push(null);
      continue;
    }
    next.push(measureOffsetBox(el, trackEl));
  }
  cachedBoxes = next;
}

function isCacheStale(index: number): boolean {
  if (!trackEl) {
    return true;
  }
  if (
    cachedBoxes.length !== options.length ||
    !cachedBoxes[index] ||
    trackEl.offsetWidth !== lastMeasuredTrackW ||
    trackEl.offsetHeight !== lastMeasuredTrackH
  ) {
    return true;
  }
  const el = itemMap.get(index);
  const cached = cachedBoxes[index];
  if (el && cached && (el.offsetWidth !== cached.w || el.offsetHeight !== cached.h)) {
    return true;
  }
  return false;
}

function getBox(index: number): RectBox | null {
  if (isCacheStale(index)) {
    measureAllBoxes();
  }
  return cachedBoxes[index] ?? null;
}

function setPillBaseSizeOnce(w: number, h: number) {
  if (!pillEl) {
    return;
  }
  const safeW = Math.max(1, w);
  const safeH = Math.max(1, h);
  if (Math.abs(safeW - layoutBaseW) > 0.25 || Math.abs(safeH - layoutBaseH) > 0.25) {
    layoutBaseW = safeW;
    layoutBaseH = safeH;
    pillEl.style.width = `${safeW.toFixed(2)}px`;
    pillEl.style.height = `${safeH.toFixed(2)}px`;
  }
}

let pillVisible = false;

function applyPillTransform(
  x: number,
  y: number,
  w: number,
  h: number,
  stretchX: number,
  stretchY: number,
) {
  if (!pillEl) {
    return;
  }
  const visW = Math.max(4, w * stretchX);
  const visH = Math.max(4, h * stretchY);
  const visX = x + (w - visW) * 0.5;
  const visY = y + (h - visH) * 0.5;
  const scaleX = visW / layoutBaseW;
  const scaleY = visH / layoutBaseH;

  pillEl.style.transform = `translate3d(${visX.toFixed(2)}px, ${visY.toFixed(2)}px, 0) scaleX(${scaleX.toFixed(4)}) scaleY(${scaleY.toFixed(4)})`;
  const shouldShow = w > 0;
  if (shouldShow !== pillVisible) {
    pillVisible = shouldShow;
    pillEl.style.opacity = shouldShow ? '1' : '0';
  }
}

function snapToBox(box: RectBox) {
  setPillBaseSizeOnce(box.w, box.h);
  sx.value = box.x;
  sy.value = box.y;
  sw.value = box.w;
  sh.value = box.h;
  sp.value = 1;
  sx.velocity = 0;
  sy.velocity = 0;
  sw.velocity = 0;
  sh.velocity = 0;
  sp.velocity = 0;
  targetBox = { ...box };
  targetPress = 1;
  if (pillEl) {
    pillEl.dataset.springState = 'idle';
  }
  applyPillTransform(box.x, box.y, box.w, box.h, 1, 1);
}

function tick(now: number) {
  const dt = lastFrameTime === 0 ? 1 / 60 : (now - lastFrameTime) / 1000;
  lastFrameTime = now;

  const doneX = stepSpring1D(sx, targetBox.x, dt, SPRING_PILL);
  const doneY = stepSpring1D(sy, targetBox.y, dt, SPRING_PILL);
  const doneW = stepSpring1D(sw, targetBox.w, dt, SPRING_SIZE);
  const doneH = stepSpring1D(sh, targetBox.h, dt, SPRING_SIZE);
  const doneP = stepSpring1D(sp, targetPress, dt, SPRING_PRESS);

  // 速度耦合液滴拉伸与体积守恒挤压：中段飞行明显拉长、落地柔和回弹归零（纯 GPU transform）
  const vxRatio = Math.min(Math.abs(sx.velocity) / 1180, 1);
  const vyRatio = Math.min(Math.abs(sy.velocity) / 1180, 1);

  const stretchX = (1 + vxRatio * 0.165 - vyRatio * 0.05) * sp.value;
  const stretchY = (1 + vyRatio * 0.14 - vxRatio * 0.06) * sp.value;

  applyPillTransform(sx.value, sy.value, sw.value, sh.value, stretchX, stretchY);

  if (
    doneX &&
    doneY &&
    doneW &&
    doneH &&
    doneP &&
    Math.abs(sp.value - targetPress) < 0.002 &&
    Math.abs(sp.velocity) < 0.02
  ) {
    sx.value = targetBox.x;
    sy.value = targetBox.y;
    sw.value = targetBox.w;
    sh.value = targetBox.h;
    sp.value = targetPress;
    sx.velocity = 0;
    sy.velocity = 0;
    sw.velocity = 0;
    sh.velocity = 0;
    sp.velocity = 0;
    applyPillTransform(
      targetBox.x,
      targetBox.y,
      targetBox.w,
      targetBox.h,
      targetPress,
      targetPress,
    );
    if (pillEl) {
      pillEl.dataset.springState = 'idle';
    }
    rafId = 0;
    lastFrameTime = 0;
    return;
  }

  rafId = window.requestAnimationFrame(tick);
}

function kickSpring() {
  if (prefersReducedMotion()) {
    snapToBox(targetBox);
    return;
  }
  if (pillEl) {
    pillEl.dataset.springState = 'moving';
  }
  if (rafId === 0) {
    lastFrameTime = 0;
    rafId = window.requestAnimationFrame(tick);
  }
}

function flyToActiveIndex(allowInitialSnap: boolean) {
  const activeIdx = options.findIndex((opt) => opt.value === value);
  if (activeIdx < 0) {
    if (rafId !== 0) {
      window.cancelAnimationFrame(rafId);
      rafId = 0;
      lastFrameTime = 0;
    }
    if (pillEl) {
      pillEl.style.opacity = '0';
      pillEl.dataset.springState = 'idle';
    }
    pillVisible = false;
    initializedSnap = false;
    return;
  }
  const box = getBox(activeIdx);
  if (!box) {
    return;
  }
  if ((!initializedSnap && allowInitialSnap) || prefersReducedMotion()) {
    initializedSnap = true;
    snapToBox(box);
    return;
  }
  initializedSnap = true;
  // 切换目标时一次性锁定基尺寸，同时立即重算当前帧 scale 保持零视觉跳变
  setPillBaseSizeOnce(box.w, box.h);
  targetBox = box;
  applyPillTransform(sx.value, sy.value, sw.value, sh.value, sp.value, sp.value);
  kickSpring();
}

function registerItem(index: number): Attachment<HTMLElement> {
  return (node) => {
    itemMap.set(index, node);
    return () => {
      if (itemMap.get(index) === node) {
        itemMap.delete(index);
      }
    };
  };
}

let ghostVisible = false;

function handleHoverEnter(index: number, event: PointerEvent) {
  if (!ghostEl || !supportsFinePointer() || event.pointerType !== 'mouse') {
    return;
  }
  const opt = options[index];
  if (!opt || opt.value === value || opt.disabled) {
    ghostVisible = false;
    ghostEl.style.opacity = '0';
    return;
  }
  const box = getBox(index);
  if (!box) {
    return;
  }
  // 直接按目标真实宽高落位而非 scaleX/scaleY，彻底杜绝非等比缩放把圆角压成椭圆
  const nextTransform = `translate3d(${box.x.toFixed(2)}px, ${box.y.toFixed(2)}px, 0)`;
  const nextW = `${box.w.toFixed(2)}px`;
  const nextH = `${box.h.toFixed(2)}px`;
  if (!ghostVisible) {
    ghostEl.style.transition = 'none';
    ghostEl.style.width = nextW;
    ghostEl.style.height = nextH;
    ghostEl.style.transform = nextTransform;
    void ghostEl.offsetWidth;
    ghostEl.style.transition = '';
    ghostVisible = true;
  } else {
    ghostEl.style.width = nextW;
    ghostEl.style.height = nextH;
    ghostEl.style.transform = nextTransform;
  }
  ghostEl.style.opacity = '1';
}

function handleTrackEnter() {
  if (cachedBoxes.length !== options.length) {
    measureAllBoxes();
  }
}

function handleTrackLeave() {
  if (ghostEl) {
    ghostVisible = false;
    ghostEl.style.opacity = '0';
  }
  if (targetPress !== 1) {
    targetPress = 1;
    kickSpring();
  }
}

function handleItemPointerDown(opt: SpringSegmentOption<T>, event: PointerEvent) {
  if (opt.disabled || event.button > 0) {
    return;
  }
  if (!prefersReducedMotion()) {
    targetPress = 0.962;
    kickSpring();
  }
  const targetEl = event.currentTarget as HTMLElement | null;
  if (targetEl) {
    spawnAcousticRipple(
      targetEl,
      event.clientX,
      event.clientY,
      variant === 'accent' ? 'glass' : 'accent',
    );
  }
}

function handleItemPointerUp() {
  if (targetPress !== 1) {
    targetPress = 1;
    if (!prefersReducedMotion()) {
      sp.velocity = Math.max(sp.velocity, 0.72);
      kickSpring();
    }
  }
}

function handleSelect(opt: SpringSegmentOption<T>) {
  if (opt.disabled) {
    return;
  }
  if (ghostEl) {
    ghostVisible = false;
    ghostEl.style.opacity = '0';
  }
  onchange?.(opt.value);
}

let isRovingRole = $derived(role === 'tablist' || role === 'radiogroup');
let rovingActiveIndex = $derived.by(() => {
  const idx = options.findIndex((opt) => opt.value === value && !opt.disabled);
  if (idx >= 0) {
    return idx;
  }
  const firstEnabled = options.findIndex((opt) => !opt.disabled);
  return Math.max(firstEnabled, 0);
});

function handleItemKeydown(index: number, event: KeyboardEvent) {
  if (!isRovingRole) {
    return;
  }
  const nextIndex = resolveRovingKeyIndex(index, event.key, options.length, (idx) =>
    Boolean(options[idx]?.disabled),
  );
  if (nextIndex === null) {
    return;
  }
  event.preventDefault();
  const nextOpt = options[nextIndex];
  if (nextOpt) {
    handleSelect(nextOpt);
    itemMap.get(nextIndex)?.focus();
  }
}

let labelSignature = $derived(options.map((opt) => `${opt.value}:${opt.label}`).join('|'));
let prevLabelSignature = '';

$effect(() => {
  // 显式追踪选中值与文案签名；绝不在值变更时 snap 覆盖当前滑移起点
  const _current = value;
  const sig = labelSignature;
  void _current;

  if (!trackEl) {
    return;
  }
  if (!initializedSnap) {
    return scheduleFastDom(
      () => {
        prevLabelSignature = sig;
        measureAllBoxes();
      },
      () => {
        flyToActiveIndex(true);
      },
    );
  }
  if (sig !== prevLabelSignature) {
    prevLabelSignature = sig;
    measureAllBoxes();
  }
  flyToActiveIndex(false);
});

$effect(() => {
  if (!trackEl || typeof ResizeObserver === 'undefined') {
    return;
  }
  const ro = new ResizeObserver(() => {
    measureAllBoxes();
    const activeIdx = options.findIndex((opt) => opt.value === value);
    if (activeIdx < 0) {
      return;
    }
    const box = cachedBoxes[activeIdx];
    if (!box) {
      return;
    }
    if (rafId === 0) {
      snapToBox(box);
    } else {
      setPillBaseSizeOnce(box.w, box.h);
      targetBox = box;
    }
  });
  ro.observe(trackEl);

  let cancelled = false;
  if (typeof document !== 'undefined' && 'fonts' in document) {
    void document.fonts.ready.then(() => {
      if (cancelled) {
        return;
      }
      measureAllBoxes();
      const activeIdx = options.findIndex((opt) => opt.value === value);
      if (activeIdx < 0) {
        return;
      }
      const box = cachedBoxes[activeIdx];
      if (box && rafId === 0) {
        snapToBox(box);
      }
    });
  }

  return () => {
    cancelled = true;
    ro.disconnect();
    if (rafId !== 0) {
      window.cancelAnimationFrame(rafId);
      rafId = 0;
    }
  };
});

let isNavRole = $derived(role === 'navigation');
</script>

{#if isNavRole}
  <nav
    bind:this={trackEl}
    aria-label={ariaLabel}
    onpointerenter={handleTrackEnter}
    onpointerleave={handleTrackLeave}
    onpointercancel={handleTrackLeave}
    style:--segment-accent={accentColor || 'var(--accent)'}
    style:--segment-radius={resolvedRadius}
    class={[
      'spring-segment-track',
      `spring-variant-${variant}`,
      `spring-layout-${layout}`,
      containerClass,
    ]}
  >
    <span bind:this={ghostEl} class="spring-ghost" aria-hidden="true"></span>
    <span
      bind:this={pillEl}
      data-spring-pill
      data-spring-state="idle"
      class={['spring-pill', `spring-pill-${variant}`, pillClass]}
      aria-hidden="true"
    ></span>

    {#each options as opt, index (opt.value)}
      {#if opt.href}
        <a
          {@attach registerItem(index)}
          href={opt.href}
          aria-current={opt.value === value ? 'location' : undefined}
          aria-label={opt.ariaLabel}
          title={opt.title}
          onpointerenter={(e) => handleHoverEnter(index, e)}
          onpointerdown={(e) => handleItemPointerDown(opt, e)}
          onpointerup={handleItemPointerUp}
          onpointercancel={handleItemPointerUp}
          onclick={() => handleSelect(opt)}
          class={[
            'spring-segment-item',
            opt.value === value ? 'spring-item-active' : 'spring-item-idle',
            itemClass,
          ]}
        >
          {#if item}
            {@render item(opt, opt.value === value, index)}
          {:else}
            <span class="relative z-10">{opt.label}</span>
          {/if}
        </a>
      {:else}
        <button
          {@attach registerItem(index)}
          type="button"
          disabled={opt.disabled}
          aria-pressed={opt.value === value}
          aria-label={opt.ariaLabel}
          title={opt.title}
          onpointerenter={(e) => handleHoverEnter(index, e)}
          onpointerdown={(e) => handleItemPointerDown(opt, e)}
          onpointerup={handleItemPointerUp}
          onpointercancel={handleItemPointerUp}
          onclick={() => handleSelect(opt)}
          class={[
            'spring-segment-item',
            opt.value === value ? 'spring-item-active' : 'spring-item-idle',
            itemClass,
          ]}
        >
          {#if item}
            {@render item(opt, opt.value === value, index)}
          {:else}
            <span class="relative z-10">{opt.label}</span>
          {/if}
        </button>
      {/if}
    {/each}
  </nav>
{:else}
  <div
    bind:this={trackEl}
    role={role}
    aria-label={ariaLabel}
    onpointerenter={handleTrackEnter}
    onpointerleave={handleTrackLeave}
    onpointercancel={handleTrackLeave}
    style:--segment-accent={accentColor || 'var(--accent)'}
    style:--segment-radius={resolvedRadius}
    class={[
      'spring-segment-track',
      `spring-variant-${variant}`,
      `spring-layout-${layout}`,
      containerClass,
    ]}
  >
    <span bind:this={ghostEl} class="spring-ghost" aria-hidden="true"></span>
    <span
      bind:this={pillEl}
      data-spring-pill
      data-spring-state="idle"
      class={['spring-pill', `spring-pill-${variant}`, pillClass]}
      aria-hidden="true"
    ></span>

    {#each options as opt, index (opt.value)}
      <button
        {@attach registerItem(index)}
        type="button"
        id={idPrefix ? `${idPrefix}-tab-${opt.value}` : undefined}
        role={role === 'tablist' ? 'tab' : role === 'radiogroup' ? 'radio' : undefined}
        disabled={opt.disabled}
        tabindex={isRovingRole ? (index === rovingActiveIndex ? 0 : -1) : undefined}
        aria-controls={role === 'tablist' && controlsId ? controlsId : undefined}
        aria-selected={role === 'tablist' ? opt.value === value : undefined}
        aria-checked={role === 'radiogroup' ? opt.value === value : undefined}
        aria-pressed={role === 'group' ? opt.value === value : undefined}
        aria-label={opt.ariaLabel}
        title={opt.title}
        onpointerenter={(e) => handleHoverEnter(index, e)}
        onpointerdown={(e) => handleItemPointerDown(opt, e)}
        onpointerup={handleItemPointerUp}
        onpointercancel={handleItemPointerUp}
        onkeydown={(e) => handleItemKeydown(index, e)}
        onclick={() => handleSelect(opt)}
        class={[
          'spring-segment-item',
          opt.value === value ? 'spring-item-active' : 'spring-item-idle',
          itemClass,
        ]}
      >
        {#if item}
          {@render item(opt, opt.value === value, index)}
        {:else}
          <span class="relative z-10">{opt.label}</span>
        {/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  @layer components {
    .spring-segment-track {
      position: relative;
      isolation: isolate;
    }

    .spring-layout-row {
      display: inline-flex;
      align-items: center;
    }

    .spring-layout-stack {
      display: flex;
      flex-direction: column;
    }

    .spring-layout-grid {
      display: grid;
    }
  }

  .spring-ghost {
    position: absolute;
    top: 0;
    left: 0;
    width: 0;
    height: 0;
    z-index: 1;
    pointer-events: none;
    border-radius: var(--segment-radius, var(--r-pill));
    background-color: var(--segment-ghost-bg);
    opacity: 0;
    transform-origin: 0 0;
    will-change: transform, opacity;
    transition:
      transform 180ms var(--ease-out),
      width 180ms var(--ease-out),
      height 180ms var(--ease-out),
      opacity 160ms var(--ease-out);
  }

  .spring-pill {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 2;
    pointer-events: none;
    opacity: 0;
    border-radius: var(--segment-radius, var(--r-pill));
    transform-origin: 0 0;
    will-change: transform;
    contain: layout style;
  }

  .spring-pill-glass,
  .spring-pill-nav,
  .spring-pill-compact {
    background: var(--pill-glass-bg);
    border: 1px solid var(--pill-glass-border);
    box-shadow:
      var(--pill-glass-shadow),
      inset 0 1px 0 var(--pill-glass-specular);
  }

  .spring-pill-accent {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--segment-accent) 100%, #ffffff 10%),
      var(--segment-accent)
    );
    border: 1px solid color-mix(in srgb, var(--segment-accent) 72%, #ffffff 28%);
    box-shadow:
      0 6px 18px -8px color-mix(in srgb, var(--segment-accent) 65%, transparent),
      inset 0 1px 0 rgba(255, 255, 255, 0.36);
  }

  .spring-pill-card {
    background: var(--pill-card-bg);
    border: 1px solid color-mix(in srgb, var(--segment-accent) 34%, var(--pill-glass-border));
    box-shadow:
      var(--pill-card-shadow),
      inset 0 1px 0 var(--pill-glass-specular),
      0 0 0 1px color-mix(in srgb, var(--segment-accent) 8%, transparent),
      0 10px 24px -12px color-mix(in srgb, var(--segment-accent) 28%, transparent);
  }

  @layer components {
    .spring-segment-item {
      position: relative;
      z-index: 3;
      overflow: hidden;
      border-radius: var(--segment-radius, var(--r-pill));
      cursor: pointer;
      user-select: none;
      text-decoration: none;
      background: transparent;
      border: 0;
      transition: color 180ms var(--ease-out);
    }
  }

  .spring-segment-item:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }

  @media (prefers-reduced-motion: reduce) {
    .spring-ghost {
      transition-duration: 0.01ms;
    }
  }
</style>
