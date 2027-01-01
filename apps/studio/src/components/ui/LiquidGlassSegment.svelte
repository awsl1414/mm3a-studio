<script module lang="ts">
export interface LiquidGlassSegmentItem<V extends string = string> {
  id: V;
  disabled?: boolean;
  title?: string;
}
</script>

<script lang="ts" generics="T extends string">
import { onMount, type Snippet, untrack } from 'svelte';
import { isPinnedLiquidSlot } from '../../lib/liquid-glass-gl';
import {
  computeDockRubberBandTransform,
  computeJellyImpactImpulse,
  computeRheologyDropletScale,
  createDualClockScheduler,
  type DropletMotionProfile,
  type TrackRubberTransform,
} from '../../lib/spring-physics';
import {
  type DropletCanvasHandle,
  LiquidSegmentController,
} from '../../lib/ui-engines/liquid-segment-controller.svelte';
import { useViewActive } from '../../lib/view-active-context';
import LiquidGlassDropletCanvas from './LiquidGlassDropletCanvas.svelte';

interface Props {
  items: ReadonlyArray<LiquidGlassSegmentItem<T>>;
  value: T | null;
  orientation?: 'horizontal' | 'vertical';
  layout?: 'equal' | 'fit' | 'wrap';
  variant?: DropletMotionProfile;
  shape?: 'rect' | 'pill';
  bare?: boolean;
  role?: 'radiogroup' | 'tablist' | 'navigation';
  ariaLabel: string;
  accent?: 'amber' | 'cyan' | 'emerald' | 'rose' | 'neutral';
  draggable?: boolean;
  refractContent?: boolean;
  pinned?: boolean;
  disabled?: boolean;
  slotName?: string;
  emitNavId?: boolean;
  class?: string;
  trackClass?: string;
  itemClass?: string;
  onTrackDeform?: (transform: TrackRubberTransform) => void;
  onChange: (next: T) => void;
  item: Snippet<
    [
      {
        item: LiquidGlassSegmentItem<T>;
        index: number;
        active: boolean;
        hovered: boolean;
        preview: boolean;
        disabled: boolean;
      },
    ]
  >;
}

const ACCENT_VARS: Record<NonNullable<Props['accent']>, string> = {
  cyan: 'var(--color-accent-cyan)',
  amber: 'var(--color-accent-amber)',
  emerald: 'var(--color-accent-emerald)',
  rose: 'var(--color-accent-rose)',
  neutral: 'var(--color-studio-ink)',
};

let {
  items,
  value,
  orientation = 'horizontal',
  layout = 'equal',
  variant = 'control',
  shape,
  bare = false,
  role = 'radiogroup',
  ariaLabel,
  accent = 'cyan',
  draggable = true,
  refractContent = true,
  pinned,
  disabled = false,
  slotName,
  emitNavId = false,
  class: rootClass = '',
  trackClass = '',
  itemClass = '',
  onTrackDeform,
  onChange,
  item: itemSnippet,
}: Props = $props();

const isViewActive = useViewActive();
let trackEl = $state<HTMLDivElement | null>(null);
let thumbEl = $state<HTMLDivElement | null>(null);
let buttonEls = $state<Array<HTMLButtonElement | null>>([]);
let dropletCanvasRef = $state<DropletCanvasHandle | null>(null);

const ctrl = new LiquidSegmentController<T>({
  getItems: () => items,
  getValue: () => value,
  getOrientation: () => orientation,
  getLayout: () => layout,
  getVariant: () => variant,
  getDraggable: () => draggable,
  getRefractContent: () => refractContent,
  getDisabled: () => disabled,
  getTrackEl: () => trackEl,
  getThumbEl: () => thumbEl,
  getButtonEls: () => buttonEls,
  getDropletCanvas: () => dropletCanvasRef,
  getViewActive: isViewActive,
  onChange: (next) => onChange(next),
  onTrackDeform: (t) => onTrackDeform?.(t),
  physics: {
    createDualClockScheduler,
    computeRheologyDropletScale,
    computeJellyImpactImpulse,
    computeDockRubberBandTransform,
  },
});

let accentColor = $derived(ACCENT_VARS[accent]);
let concentricRadius = $derived.by(() => {
  const combined = `${rootClass} ${trackClass}`;
  const hasTrackVar = /--lg-seg-track-radius\s*:/.test(combined);
  const hasThumbVar = /--lg-seg-thumb-radius\s*:/.test(combined);
  const hasPaddingVar = /--lg-seg-track-padding\s*:/.test(combined);
  const hasExplicitRectRadius =
    combined.includes('rounded-[var(--studio-radius-') ||
    (hasTrackVar && !/--lg-seg-track-radius\s*:\s*9999px/.test(combined));
  const isPill =
    layout !== 'wrap' &&
    shape !== 'rect' &&
    (shape === 'pill' ||
      variant === 'dock' ||
      /(?:^|\s)rounded-full(?:\s|$)/.test(combined) ||
      /--lg-seg-track-radius\s*:\s*9999px/.test(combined) ||
      /--lg-seg-thumb-radius\s*:\s*9999px/.test(combined) ||
      (orientation === 'horizontal' && !hasExplicitRectRadius));

  let paddingCss: string | undefined;
  if (!hasPaddingVar) {
    if (bare) paddingCss = '0px';
    else if (/(?:^|\s)p-0\.5(?:\s|$)/.test(combined)) paddingCss = '2px';
    else if (/(?:^|\s)p-\[3px\](?:\s|$)/.test(combined)) paddingCss = '3px';
    else if (/(?:^|\s)p-1(?:\s|$)/.test(combined)) paddingCss = '4px';
    else if (/(?:^|\s)p-1\.5(?:\s|$)/.test(combined)) paddingCss = '6px';
    else if (/(?:^|\s)p-2(?:\s|$)/.test(combined)) paddingCss = '8px';
  }

  let trackRadiusCss: string | undefined;
  if (!hasTrackVar) {
    if (isPill) trackRadiusCss = '9999px';
    else if (combined.includes('rounded-[var(--studio-radius-control)]'))
      trackRadiusCss = 'var(--studio-radius-control)';
    else if (combined.includes('rounded-[var(--studio-radius-card)]'))
      trackRadiusCss = 'var(--studio-radius-card)';
    else if (combined.includes('rounded-[var(--studio-radius-inner)]'))
      trackRadiusCss = 'var(--studio-radius-inner)';
    else if (combined.includes('rounded-[var(--studio-radius-segment)]'))
      trackRadiusCss = 'var(--studio-radius-segment)';
  }

  const thumbRadiusCss = !hasThumbVar && isPill ? '9999px' : undefined;
  return { isPill, paddingCss, trackRadiusCss, thumbRadiusCss };
});
let layoutClass = $derived.by(() => {
  const hasCustomGap = /(?:^|\s)gap-/.test(`${rootClass} ${trackClass}`);
  const gap = hasCustomGap ? '' : ' gap-1';
  if (orientation === 'vertical') return `flex flex-col${gap}`;
  if (layout === 'fit') return `inline-flex items-center${gap}`;
  if (layout === 'wrap') return `flex flex-wrap items-center${gap}`;
  return `grid grid-flow-col auto-cols-fr${gap}`;
});
let sceneVersion = $derived(
  `${items.map((entry) => `${entry.id}:${entry.disabled ? 1 : 0}:${entry.title ?? ''}`).join('|')}|${disabled ? 1 : 0}`,
);
let hoverPillBox = $derived.by(() => {
  const rect = ctrl.hoverRect;
  if (!rect) return null;
  return {
    w: rect.w,
    h: rect.h,
    transform: `translate3d(${rect.x.toFixed(2)}px, ${rect.y.toFixed(2)}px, 0)`,
  };
});

function buttonRole(): 'radio' | 'tab' | undefined {
  if (role === 'radiogroup') return 'radio';
  if (role === 'tablist') return 'tab';
  return undefined;
}

$effect(() => {
  const _currentValue = value;
  const _count = items.length;
  const _orient = orientation;
  const _layout = layout;
  const _el = trackEl;
  const _active = isViewActive();
  void _currentValue;
  void _count;
  void _orient;
  void _layout;
  void _el;
  void _active;
  untrack(() => {
    ctrl.syncSelectionEffect();
  });
});

$effect(() => {
  const el = thumbEl;
  if (!el) return;
  untrack(() => {
    ctrl.syncThumbDom();
  });
});

onMount(() => ctrl.mount());
</script>

<div
  bind:this={trackEl}
  class={`lg-seg-track relative isolate select-none ${layoutClass} ${
    bare ? 'lg-seg-bare' : ''
  } ${disabled ? 'lg-seg-disabled' : ''} ${rootClass} ${trackClass}`}
  role={role === 'navigation' ? undefined : role}
  aria-label={ariaLabel}
  aria-disabled={disabled ? 'true' : undefined}
  data-liquid-segment-slot={slotName}
  data-variant={variant}
  data-shape={concentricRadius.isPill ? 'pill' : 'rect'}
  data-orientation={orientation}
  data-optical-engine={ctrl.effectiveOpticalEngine}
  data-gl-active="0"
  data-droplet-alpha="0.000"
  data-droplet-scale-x="1.0000"
  data-droplet-scale-y="1.0000"
  data-dispersion-gain="0.000"
  data-jelly-energy="0.000"
  data-kbd-focus={ctrl.keyboardFocusVisible ? '1' : '0'}
  data-dragging={ctrl.isDragging ? '1' : '0'}
  style:--lg-seg-accent={accentColor}
  style:--lg-seg-track-padding={concentricRadius.paddingCss}
  style:--lg-seg-track-radius={concentricRadius.trackRadiusCss}
  style:--lg-seg-thumb-radius={concentricRadius.thumbRadiusCss}
  style:transform={!bare && ctrl.hasTrackDeform
    ? `translate3d(${ctrl.trackRubber.translateX}px, ${ctrl.trackRubber.translateY}px, 0) scaleX(${ctrl.trackRubber.scaleX}) scaleY(${ctrl.trackRubber.scaleY})`
    : undefined}
  style:transform-origin={!bare && ctrl.hasTrackDeform ? ctrl.trackRubber.origin : undefined}
  onpointerdown={(e) => ctrl.handleTrackPointerDown(e)}
  onpointermove={(e) => ctrl.handleTrackPointerMove(e)}
  onpointerup={() => ctrl.finishDrag(false)}
  onpointercancel={() => ctrl.finishDrag(true)}
  onpointerleave={() => ctrl.handleTrackPointerLeave()}
  onfocusout={(e) => ctrl.handleTrackFocusOut(e)}
  onkeydown={(e) => ctrl.handleKeydown(e)}
>
  <!-- 磁吸悬停幽灵丸（直接同步真实宽高 + translate3d，严禁非等比 scale 拉伸圆角与内描边） -->
  {#if ctrl.measuredReady}
    <div
      aria-hidden="true"
      data-hover-visible={ctrl.showHoverPill && hoverPillBox && ctrl.motionSpec.enableMagneticHover ? '1' : '0'}
      data-suppressed={ctrl.isHoverSuppressed ? '1' : '0'}
      class="lg-seg-hover-pill pointer-events-none absolute top-0 left-0"
      style:width={`${(hoverPillBox?.w ?? ctrl.thumbBaseW).toFixed(2)}px`}
      style:height={`${(hoverPillBox?.h ?? ctrl.thumbBaseH).toFixed(2)}px`}
      style:opacity={ctrl.showHoverPill && hoverPillBox && ctrl.motionSpec.enableMagneticHover ? '1' : '0'}
      style:transform={hoverPillBox?.transform ?? 'translate3d(0px, 0px, 0)'}
    ></div>
  {/if}

  <!-- 静息态珠光/磨砂/哑光陶瓷胶囊（稳定目标尺寸 + 纯 GPU transform 滑移形变，动画期零 Layout 重排） -->
  {#if ctrl.measuredReady && ctrl.hasActiveSelection}
    <div
      bind:this={thumbEl}
      aria-hidden="true"
      data-animating={ctrl.isAnimating ? '1' : '0'}
      data-pressed={ctrl.isPressed ? '1' : '0'}
      class={[
        'lg-seg-thumb pointer-events-none absolute top-0 left-0 overflow-hidden',
        ctrl.materialSpec.thumbClass,
        {
          'lg-seg-thumb-dragging': ctrl.isDragging,
          'lg-seg-thumb-active': ctrl.isDragging || ctrl.isAnimating || ctrl.isPressed,
          'lg-seg-thumb-fallback-live': ctrl.isFallbackLensLive,
        },
      ]}
      style:width={`${ctrl.thumbBaseW}px`}
      style:height={`${ctrl.thumbBaseH}px`}
    >
      <div class="lg-seg-specular-overlay"></div>
    </div>
  {/if}

  <!-- 120fps WebGL2 真光学 Snell 折射 + 5 通道 Cauchy 色散液滴覆层（静息态 0% GPU） -->
  <LiquidGlassDropletCanvas
    bind:this={dropletCanvasRef}
    {trackEl}
    {buttonEls}
    {variant}
    {orientation}
    {bare}
    pinned={isPinnedLiquidSlot({ pinned, variant, slotName })}
    enabled={ctrl.hasLiquidOptics}
    {accentColor}
    {slotName}
    {sceneVersion}
    onEngineChange={(next) => ctrl.handleEngineChange(next)}
    onTelemetry={(telemetry) => ctrl.handleDropletTelemetry(telemetry)}
  />

  <!-- 底层真实交互按钮槽（透明底、恒定几何，确保零跳变与完整键盘/无障碍语义） -->
  {#each ctrl.renderedItems as { entry, idx, isActive, isPreview, isItemDisabled, itemLensScale, itemLensBrightness } (entry.id)}
    <button
      bind:this={buttonEls[idx]}
      type="button"
      role={buttonRole()}
      aria-checked={role === 'radiogroup' ? isActive : undefined}
      aria-selected={role === 'tablist' ? isActive : undefined}
      aria-current={role === 'navigation' && isActive ? 'page' : undefined}
      tabindex={isActive || (!ctrl.hasActiveSelection && idx === 0) ? 0 : -1}
      disabled={isItemDisabled}
      title={entry.title}
      data-nav-id={emitNavId ? entry.id : undefined}
      data-segment-id={entry.id}
      data-active={isActive ? '1' : '0'}
      data-preview={isPreview ? '1' : '0'}
      data-lens-scale={itemLensScale > 1.0005 ? itemLensScale.toFixed(4) : undefined}
      style:transform={itemLensScale > 1.0005 ? `scale(${itemLensScale.toFixed(4)})` : undefined}
      style:filter={itemLensBrightness > 1.005
        ? `brightness(${itemLensBrightness.toFixed(3)})`
        : undefined}
      class={`lg-seg-btn relative z-10 min-w-0 cursor-pointer border border-transparent bg-transparent ${
        orientation === 'vertical' ? 'text-left' : 'text-center'
      } outline-none disabled:cursor-not-allowed ${itemClass}`}
      onpointerenter={() => ctrl.handleItemPointerEnter(entry.id, idx)}
      onpointerleave={() => ctrl.handleItemPointerLeave(entry.id)}
      onclick={() => ctrl.handleButtonClick(entry.id)}
    >
      {@render itemSnippet({
        item: entry,
        index: idx,
        active: isActive,
        hovered: ctrl.hoveredId === entry.id && !ctrl.isHoverSuppressed,
        preview: isPreview,
        disabled: isItemDisabled,
      })}
    </button>
  {/each}
</div>

<style>
  .lg-seg-track {
    contain: layout style;
    overflow: visible;
    touch-action: pan-y;
    border-radius: var(--lg-seg-track-radius, var(--studio-radius-segment, 18px));
    border: 1px solid var(--studio-card-border-soft, var(--color-studio-border-soft));
    background-color: color-mix(in oklab, var(--color-studio-elevated) 62%, transparent);
    padding: var(--lg-seg-track-padding, 4px);
    box-shadow: inset 0 1px 2px color-mix(in oklab, var(--color-studio-ink) 4.5%, transparent);
  }

  :global(:root[data-scheme='dark']) .lg-seg-track:not(.lg-seg-bare) {
    background-color: color-mix(in oklab, var(--color-studio-surface) 78%, transparent);
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.35);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-seg-track:not(.lg-seg-bare) {
      background-color: color-mix(in oklab, var(--color-studio-surface) 78%, transparent);
      box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.35);
    }
  }

  .lg-seg-bare {
    border-color: transparent;
    background-color: transparent;
    padding: 0;
    box-shadow: none;
  }

  .lg-seg-track[data-orientation='vertical'] {
    touch-action: pan-x;
  }

  .lg-seg-track[data-variant='dock'] {
    touch-action: none;
  }

  .lg-seg-disabled {
    border-color: var(--color-studio-border-soft);
    background-color: color-mix(in oklab, var(--color-studio-surface) 64%, var(--color-studio-bg));
  }

  /* 磁吸悬停幽灵丸：仅在精准指针设备上可见，局部 layout/paint 隔离下直接过渡宽高以维持严格同心圆角 */
  .lg-seg-hover-pill {
    display: none;
    z-index: 1;
    contain: layout style paint;
    transform-origin: 0 0;
    border-radius: var(
      --lg-seg-thumb-radius,
      max(
        6px,
        calc(
          var(--lg-seg-track-radius, var(--studio-radius-segment, 18px)) -
            var(--lg-seg-track-padding, 4px)
        )
      )
    );
    background-color: color-mix(in oklab, var(--color-studio-ink) 5.5%, transparent);
    box-shadow: inset 0 0 0 0.5px color-mix(in oklab, var(--color-studio-ink) 7%, transparent);
    transition-property: opacity, transform, width, height;
    transition-duration: 140ms, 190ms, 190ms, 190ms;
    transition-timing-function:
      ease,
      cubic-bezier(0.22, 1, 0.36, 1),
      cubic-bezier(0.22, 1, 0.36, 1),
      cubic-bezier(0.22, 1, 0.36, 1);
  }

  .lg-seg-hover-pill[data-suppressed='1'] {
    transition-duration: 0ms, 0ms, 0ms, 0ms;
  }

  @media (hover: hover) and (pointer: fine) {
    .lg-seg-hover-pill {
      display: block;
    }
  }

  :global(:root[data-scheme='dark']) .lg-seg-hover-pill {
    background-color: rgba(255, 255, 255, 0.06);
    box-shadow: inset 0 0 0 0.5px rgba(255, 255, 255, 0.08);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-seg-hover-pill {
      background-color: rgba(255, 255, 255, 0.06);
      box-shadow: inset 0 0 0 0.5px rgba(255, 255, 255, 0.08);
    }
  }

  .lg-seg-thumb {
    z-index: 2;
    transform-origin: 0 0;
    border-radius: var(
      --lg-seg-thumb-radius,
      max(
        6px,
        calc(
          var(--lg-seg-track-radius, var(--studio-radius-segment, 18px)) -
            var(--lg-seg-track-padding, 4px)
        )
      )
    );
    contain: layout style;
    will-change: auto;
  }

  .lg-seg-thumb.lg-seg-thumb-active {
    will-change: transform, opacity;
  }

  /* 液态玻璃静息丸：WebGL2 淡出时底丸始终保持洁净静息态，绝不注入降级青/琥珀描边或重阴影 */
  .lg-seg-thumb-liquid {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 4.5%, rgba(255, 255, 255, 0.9));
    background-image: linear-gradient(180deg, rgba(255, 255, 255, 0.64) 0%, transparent 58%);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.96),
      0 1px 2.5px rgba(17, 19, 24, 0.06),
      0 3px 10px -4px rgba(17, 19, 24, 0.08),
      0 0 0 0.5px rgba(17, 19, 24, 0.055);
  }

  :global(:root[data-scheme='dark']) .lg-seg-thumb-liquid {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 6%, rgba(255, 255, 255, 0.12));
    background-image: linear-gradient(180deg, rgba(255, 255, 255, 0.14) 0%, transparent 58%);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.2),
      0 2px 6px rgba(0, 0, 0, 0.32),
      0 0 0 0.5px rgba(255, 255, 255, 0.1);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-seg-thumb-liquid {
      background-color: color-mix(in oklab, var(--lg-seg-accent) 6%, rgba(255, 255, 255, 0.12));
      background-image: linear-gradient(180deg, rgba(255, 255, 255, 0.14) 0%, transparent 58%);
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.2),
        0 2px 6px rgba(0, 0, 0, 0.32),
        0 0 0 0.5px rgba(255, 255, 255, 0.1);
    }
  }

  /* 悬浮底栏 dock 变体静息态：纯中性无描边珠光丸（WebGL2 交叉淡出至停稳全过程外观一致，零跳变） */
  .lg-seg-track[data-variant='dock'] .lg-seg-thumb-liquid:not(.lg-seg-thumb-fallback-live) {
    background-color: rgba(17, 19, 24, 0.065);
    background-image: none;
    box-shadow: inset 0 1px 0 0 rgba(255, 255, 255, 0.75);
  }

  :global(:root[data-scheme='dark'])
    .lg-seg-track[data-variant='dock']
    .lg-seg-thumb-liquid:not(.lg-seg-thumb-fallback-live) {
    background-color: rgba(255, 255, 255, 0.14);
    background-image: none;
    box-shadow: inset 0 1px 0 0 rgba(255, 255, 255, 0.22);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme]))
      .lg-seg-track[data-variant='dock']
      .lg-seg-thumb-liquid:not(.lg-seg-thumb-fallback-live) {
      background-color: rgba(255, 255, 255, 0.14);
      background-image: none;
      box-shadow: inset 0 1px 0 0 rgba(255, 255, 255, 0.22);
    }
  }

  .lg-seg-track[data-variant='dock']
    .lg-seg-thumb-liquid:not(.lg-seg-thumb-fallback-live)
    .lg-seg-specular-overlay {
    opacity: 0;
  }

  /* 仅无 WebGL2 退化态（.lg-seg-thumb-fallback-live）允许绘制 CSS 冰晶彩边与悬浮投影 */
  .lg-seg-thumb-liquid.lg-seg-thumb-fallback-live {
    z-index: 18;
    background-color: rgba(255, 255, 255, 0.14);
    -webkit-backdrop-filter: blur(1.5px) saturate(215%) contrast(1.06) brightness(1.06);
    backdrop-filter: blur(1.5px) saturate(215%) contrast(1.06) brightness(1.06);
    background-image:
      radial-gradient(
        110% 44% at var(--lg-seg-light-x, 50%) 0%,
        rgba(255, 255, 255, 0.34),
        transparent 48%
      ),
      linear-gradient(
        180deg,
        rgba(255, 255, 255, 0.22) 0%,
        transparent 28%,
        transparent 78%,
        color-mix(in oklab, var(--lg-seg-accent) 12%, transparent) 100%
      );
    box-shadow:
      inset 0 1.5px 0 0 rgba(255, 255, 255, 0.92),
      inset 1.5px 0 0 0 color-mix(in oklab, #ffffff 56%, var(--color-accent-cyan)),
      inset -1.5px 0 0 0 color-mix(in oklab, #ffffff 52%, var(--color-accent-amber)),
      inset 0 -1px 0 0 color-mix(in oklab, var(--color-accent-cyan) 42%, transparent),
      0 14px 32px -8px var(--lg-droplet-shadow, rgba(17, 19, 24, 0.22)),
      0 4px 12px -2px var(--lg-droplet-shadow, rgba(17, 19, 24, 0.12)),
      0 0 0 1px var(--lg-droplet-rim-outer, rgba(17, 19, 24, 0.14));
  }

  .lg-seg-thumb-liquid.lg-seg-thumb-fallback-live.lg-seg-thumb-dragging {
    box-shadow:
      inset 0 1.5px 0 0 rgba(255, 255, 255, 0.96),
      inset 1.5px 0 0 0 color-mix(in oklab, #ffffff 58%, var(--color-accent-cyan)),
      inset -1.5px 0 0 0 color-mix(in oklab, #ffffff 54%, var(--color-accent-amber)),
      inset 0 -1.5px 0 0 color-mix(in oklab, var(--color-accent-cyan) 48%, var(--color-accent-amber)),
      0 16px 36px -8px var(--lg-droplet-shadow, rgba(17, 19, 24, 0.24)),
      0 4px 12px -2px var(--lg-droplet-shadow, rgba(17, 19, 24, 0.14)),
      0 0 0 1px var(--lg-droplet-rim-outer, rgba(255, 255, 255, 0.45));
  }

  :global(:root[data-scheme='dark']) .lg-seg-thumb-liquid.lg-seg-thumb-fallback-live {
    background-color: rgba(255, 255, 255, 0.08);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-seg-thumb-liquid.lg-seg-thumb-fallback-live {
      background-color: rgba(255, 255, 255, 0.08);
    }
  }

  :global(:root[data-os='linux']) .lg-seg-thumb-liquid.lg-seg-thumb-fallback-live {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  /* 经典磨砂材质：柔和缎面半透明磨砂层 + 顶部细微高光边 */
  .lg-seg-thumb-frosted {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 10%, color-mix(in oklab, var(--color-studio-panel) 84%, transparent));
    -webkit-backdrop-filter: blur(10px) saturate(135%);
    backdrop-filter: blur(10px) saturate(135%);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.45),
      0 1px 3px rgba(17, 19, 24, 0.08),
      0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 30%, var(--color-studio-border));
  }

  :global(:root[data-scheme='dark']) .lg-seg-thumb-frosted {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 12%, rgba(255, 255, 255, 0.09));
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.16),
      0 2px 6px rgba(0, 0, 0, 0.28),
      0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 34%, var(--color-studio-border));
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-seg-thumb-frosted {
      background-color: color-mix(in oklab, var(--lg-seg-accent) 12%, rgba(255, 255, 255, 0.09));
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.16),
        0 2px 6px rgba(0, 0, 0, 0.28),
        0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 34%, var(--color-studio-border));
    }
  }

  :global(:root[data-os='linux']) .lg-seg-thumb-frosted {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  /* 精密哑光实色（off）：零模糊、双层硬件抬升投影与顶部极细倒角高光，物理动效由统一弹簧引擎驱动 */
  .lg-seg-thumb-off {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 7%, var(--color-studio-panel));
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.88),
      0 1px 2px rgba(17, 19, 24, 0.08),
      0 3px 8px -3px rgba(17, 19, 24, 0.1),
      0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 34%, var(--color-studio-border));
  }

  :global(:root[data-scheme='dark']) .lg-seg-thumb-off {
    background-color: color-mix(in oklab, var(--lg-seg-accent) 11%, var(--color-studio-elevated));
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.11),
      0 2px 6px rgba(0, 0, 0, 0.36),
      0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 38%, var(--color-studio-border));
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .lg-seg-thumb-off {
      background-color: color-mix(in oklab, var(--lg-seg-accent) 11%, var(--color-studio-elevated));
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.11),
        0 2px 6px rgba(0, 0, 0, 0.36),
        0 0 0 1px color-mix(in oklab, var(--lg-seg-accent) 38%, var(--color-studio-border));
    }
  }

  .lg-seg-specular-overlay {
    display: none;
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
  }

  .lg-seg-thumb-fallback-live .lg-seg-specular-overlay {
    display: block;
    background:
      linear-gradient(
        180deg,
        color-mix(in oklab, #ffffff calc(8% + var(--lg-seg-motion, 0) * 14%), transparent) 0%,
        transparent 24%,
        transparent 80%,
        color-mix(
            in oklab,
            var(--color-accent-cyan) calc(var(--lg-seg-motion, 0) * 16%),
            transparent
          )
          100%
      ),
      radial-gradient(
        75% 32% at 22% 100%,
        color-mix(
          in oklab,
          var(--color-accent-cyan) calc(var(--lg-seg-motion, 0) * 20%),
          transparent
        ),
        transparent 72%
      ),
      radial-gradient(
        75% 32% at 78% 100%,
        color-mix(
          in oklab,
          var(--color-accent-amber) calc(var(--lg-seg-motion, 0) * 18%),
          transparent
        ),
        transparent 72%
      );
  }

  .lg-seg-btn {
    border-radius: var(
      --lg-seg-thumb-radius,
      max(
        6px,
        calc(
          var(--lg-seg-track-radius, var(--studio-radius-segment, 18px)) -
            var(--lg-seg-track-padding, 4px)
        )
      )
    );
    transform-origin: center;
    transition: color 140ms ease;
  }

  /* 仅键盘导航显式触发焦点轮廓，防止点击滑移中提前画出实边框抢戏 */
  .lg-seg-track[data-kbd-focus='1'] .lg-seg-btn:focus-visible {
    box-shadow: 0 0 0 2px color-mix(in oklab, var(--color-accent-cyan) 72%, transparent);
  }

  .lg-seg-btn:disabled {
    color: var(--color-studio-disabled);
  }

  @media (prefers-reduced-transparency: reduce) {
    .lg-seg-thumb-liquid.lg-seg-thumb-fallback-live,
    .lg-seg-thumb-frosted {
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
    }
  }

  :global(:root[data-motion-style='minimal']) .lg-seg-hover-pill,
  :global(:root[data-motion-style='minimal']) .lg-seg-btn {
    transition: none;
  }
</style>
