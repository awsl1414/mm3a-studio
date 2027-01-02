<script module lang="ts">
import type { MobileTabId } from '../../lib/platform-registry';

export interface MobileBottomDockTab {
  readonly id: MobileTabId;
  readonly iconKey: 'radio' | 'sliders' | 'cpu' | 'settings';
  readonly label: string;
  readonly disabled?: boolean;
  readonly showUpdateDot?: boolean;
}
</script>

<script lang="ts">
import { Cpu, Lock, Radio, Settings, Sliders } from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { getMessages } from '../../lib/i18n';
import type { ExternalLensStretch } from '../../lib/liquid-glass';
import { createDockMotionDriver } from '../../lib/mobile/dock-motion-driver';
import {
  IDENTITY_EXTERNAL_LENS_STRETCH,
  MOBILE_DOCK_LENS_CAPS,
} from '../../lib/mobile/tab-bar-motion';
import { MOBILE_TAB_REGISTRY } from '../../lib/platform-registry';
import {
  IDENTITY_TRACK_RUBBER_TRANSFORM,
  type TrackRubberTransform,
} from '../../lib/spring-physics';
import { glassStore, i18nStore, onboardingStore } from '../../lib/stores';
import { motionStore } from '../../lib/stores/motion.svelte';
import type { StudioLocale } from '../../lib/types';
import { LiquidGlassSegment } from '../ui';

interface Props {
  activeTab: MobileTabId;
  onChange: (next: MobileTabId) => void;
  tabs?: readonly MobileBottomDockTab[];
  locked?: boolean;
  lockedNotice?: string;
  ariaLabel?: string;
  locale?: StudioLocale;
  onLockedAttempt?: () => void;
}

let {
  activeTab,
  onChange,
  tabs,
  locked = false,
  lockedNotice,
  ariaLabel,
  locale,
  onLockedAttempt,
}: Props = $props();

let resolvedLocale = $derived<StudioLocale>(locale ?? i18nStore.locale);
let localeCommon = $derived(getMessages(resolvedLocale).common);

let resolvedTabs = $derived<readonly MobileBottomDockTab[]>(
  tabs && tabs.length > 0
    ? tabs
    : MOBILE_TAB_REGISTRY.map((tab) => ({
        id: tab.id,
        iconKey: tab.iconKey,
        label: localeCommon.mobileTabs[tab.id],
      })),
);

let segmentItems = $derived(
  resolvedTabs.map((tab) => ({
    id: tab.id,
    disabled: locked || Boolean(tab.disabled),
    title: tab.label,
  })),
);

let tabLookup = $derived(new Map(resolvedTabs.map((tab) => [tab.id, tab])));
let activeIndex = $derived(Math.max(0, resolvedTabs.findIndex((tab) => tab.id === activeTab)));
let resolvedAriaLabel = $derived(ariaLabel ?? localeCommon.mobile.bottomNavAriaLabel);
let resolvedLockedNotice = $derived(lockedNotice ?? localeCommon.notices.otaNavigationLocked);

let navEl = $state<HTMLElement | null>(null);
let trackDeform = $state<TrackRubberTransform>({ ...IDENTITY_TRACK_RUBBER_TRANSFORM });
let externalStretch = $state<ExternalLensStretch>(IDENTITY_EXTERNAL_LENS_STRETCH);
let hasTrackDeform = $derived(
  trackDeform.translateX !== 0 ||
    trackDeform.translateY !== 0 ||
    trackDeform.scaleX !== 1 ||
    trackDeform.scaleY !== 1,
);

const dockMotion = createDockMotionDriver({
  getNavEl: () => navEl,
  getSelectedIndex: () => activeIndex,
  getGlassMode: () => glassStore.mode,
  isInstantMotion: () => motionStore.effectiveSpec.indicatorStrategy === 'instant',
  isRestrainedMotion: () => motionStore.effectiveSpec.indicatorStrategy === 'smooth-spring',
  isLocked: () => locked,
  onFrame: (deform, stretch) => {
    trackDeform = deform;
    externalStretch = stretch;
  },
});

let scrubTrackCleanup: (() => void) | null = null;

function stopScrubTracker(): void {
  if (scrubTrackCleanup) {
    scrubTrackCleanup();
    scrubTrackCleanup = null;
  }
}

function trackDockScrubHintCompletion(event: PointerEvent): void {
  if (typeof window === 'undefined' || onboardingStore.mobileDockScrubLearned) return;
  stopScrubTracker();
  const pointerId = event.pointerId;
  const startX = event.clientX;
  let movedFarEnough = false;
  const onMove = (e: PointerEvent) => {
    if (e.pointerId !== pointerId) return;
    if (Math.abs(e.clientX - startX) >= 16) {
      movedFarEnough = true;
    }
  };
  const onEnd = (e: PointerEvent) => {
    if (e.pointerId !== pointerId) return;
    const learned = e.type === 'pointerup' && movedFarEnough;
    stopScrubTracker();
    if (learned) {
      void onboardingStore.markMobileDockScrubLearned();
    }
  };
  const onBlur = () => stopScrubTracker();
  window.addEventListener('pointermove', onMove, { passive: true });
  window.addEventListener('pointerup', onEnd);
  window.addEventListener('pointercancel', onEnd);
  window.addEventListener('blur', onBlur);
  scrubTrackCleanup = () => {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onEnd);
    window.removeEventListener('pointercancel', onEnd);
    window.removeEventListener('blur', onBlur);
  };
}

onMount(() => () => {
  stopScrubTracker();
  dockMotion.destroy();
});

$effect(() => {
  const isBlocked =
    locked ||
    glassStore.mode !== 'liquid' ||
    motionStore.effectiveSpec.indicatorStrategy === 'instant';
  if (isBlocked) {
    untrack(() => dockMotion.resetImmediate());
  }
});

$effect(() => {
  const idx = activeIndex;
  untrack(() => dockMotion.syncSelection(idx));
});

function handleSegmentChange(next: MobileTabId): void {
  if (locked) {
    onLockedAttempt?.();
    return;
  }
  onChange(next);
}

function handleDockPointerDown(event: PointerEvent): void {
  if (locked) {
    onLockedAttempt?.();
    return;
  }
  if (event.button === 0) {
    trackDockScrubHintCompletion(event);
  }
  dockMotion.handlePointerDown(event);
}

/**
 * 为 LiquidGlassSegment 渲染的真实按钮同步 `data-mobile-tab` 属性，
 * 使几何门禁与交互测试可直接定位每枚 4-Tab 按钮而无需修改共享原语。
 */
$effect(() => {
  const node = navEl;
  void resolvedTabs.length;
  void locked;
  if (!node) return;
  const apply = () => {
    const buttons = node.querySelectorAll<HTMLButtonElement>('button[data-segment-id]');
    for (const btn of buttons) {
      const id = btn.dataset.segmentId;
      if (id) {
        btn.dataset.mobileTab = id;
      }
    }
  };
  apply();
  const observer = typeof MutationObserver !== 'undefined' ? new MutationObserver(apply) : null;
  observer?.observe(node, { childList: true, subtree: true });
  return () => {
    observer?.disconnect();
  };
});
</script>

<div
  class="mobile-bottom-dock-anchor pointer-events-none fixed inset-x-0 z-40 flex justify-center"
>
  <nav
    bind:this={navEl}
    data-testid="mobile-bottom-nav"
    data-locked={locked ? '1' : '0'}
    data-deformed={hasTrackDeform ? '1' : '0'}
    aria-label={resolvedAriaLabel}
    onpointerdown={handleDockPointerDown}
    oncontextmenu={(e) => e.preventDefault()}
    style:transform={hasTrackDeform
      ? `translate3d(${trackDeform.translateX}px, ${trackDeform.translateY}px, 0) scaleX(${trackDeform.scaleX}) scaleY(${trackDeform.scaleY})`
      : undefined}
    style:transform-origin={hasTrackDeform ? trackDeform.origin : undefined}
    class={[
      'mobile-bottom-dock-capsule pointer-events-auto relative mx-3 w-[calc(100%-1.5rem)] max-w-[404px] rounded-full border p-0 min-[376px]:mx-4 min-[376px]:w-[calc(100%-2rem)]',
      locked ? 'mobile-bottom-dock-locked' : '',
    ]}
  >
    {#if locked}
      <div
        data-testid="mobile-bottom-nav-lock-banner"
        role="status"
        class="mobile-bottom-dock-lock-banner pointer-events-auto absolute bottom-[calc(100%+8px)] left-1/2 flex max-w-[calc(100%-1rem)] -translate-x-1/2 items-center justify-center gap-1.5 whitespace-nowrap rounded-full border border-accent-amber/35 bg-studio-panel px-3 py-1 text-[11px] font-medium text-accent-amber shadow-sm"
      >
        <Lock class="h-3 w-3 shrink-0" aria-hidden="true" />
        <span class="truncate">{resolvedLockedNotice}</span>
      </div>
      <!-- Chromium / WebKit 会吞掉 disabled <button> 上的指针与点击事件；在整枚胶囊上铺设透明捕获取代层以稳定触发锁定提示。 -->
      <button
        type="button"
        data-testid="mobile-bottom-nav-lock-overlay"
        aria-label={resolvedLockedNotice}
        onpointerdown={(e) => e.stopPropagation()}
        onclick={(e) => {
          e.stopPropagation();
          onLockedAttempt?.();
        }}
        class="absolute inset-0 z-30 cursor-not-allowed rounded-full border-0 bg-transparent p-0"
      ></button>
    {/if}

    <LiquidGlassSegment
      items={segmentItems}
      value={activeTab}
      orientation="horizontal"
      layout="equal"
      variant="dock"
      lensMode="tab"
      lensCaps={MOBILE_DOCK_LENS_CAPS}
      {externalStretch}
      bare={true}
      role="navigation"
      ariaLabel={resolvedAriaLabel}
      accent="cyan"
      draggable={!locked}
      disabled={locked}
      slotName="mobile-bottom-dock"
      class="[--lg-seg-track-padding:4px] [--lg-seg-thumb-radius:9999px]"
      trackClass="gap-1"
      itemClass="flex min-h-[52px] min-w-[60px] flex-col items-center justify-center gap-0.5 rounded-full px-1.5 py-1.5 text-center"
      onChange={handleSegmentChange}
    >
      {#snippet item({ item: entry, active, preview })}
        <span
          data-highlighted={!locked && (active || preview) ? '1' : '0'}
          data-preview-active={!locked && preview ? '1' : '0'}
          class={`mobile-dock-tab-content inline-flex flex-col items-center justify-center gap-0.5 transition-colors duration-150 ${
            locked
              ? 'text-studio-disabled'
              : active || preview
                ? 'text-accent-cyan'
                : 'text-studio-muted'
          }`}
        >
          <span class="relative inline-flex shrink-0">
            {#if tabLookup.get(entry.id)?.iconKey === 'radio'}
              <Radio
                class="h-5 w-5 shrink-0"
                strokeWidth={!locked && (active || preview) ? 2.15 : 1.85}
                aria-hidden="true"
              />
            {:else if tabLookup.get(entry.id)?.iconKey === 'sliders'}
              <Sliders
                class="h-5 w-5 shrink-0"
                strokeWidth={!locked && (active || preview) ? 2.15 : 1.85}
                aria-hidden="true"
              />
            {:else if tabLookup.get(entry.id)?.iconKey === 'cpu'}
              <Cpu
                class="h-5 w-5 shrink-0"
                strokeWidth={!locked && (active || preview) ? 2.15 : 1.85}
                aria-hidden="true"
              />
            {:else}
              <Settings
                class="h-5 w-5 shrink-0"
                strokeWidth={!locked && (active || preview) ? 2.15 : 1.85}
                aria-hidden="true"
              />
            {/if}
            {#if !locked && tabLookup.get(entry.id)?.showUpdateDot}
              <span
                data-testid="mobile-dock-firmware-update-dot"
                aria-label={localeCommon.firmwareBadge.navUpdateDotAriaLabel}
                class="absolute -top-0.5 -right-1 h-1.5 w-1.5 rounded-full bg-accent-amber"
              ></span>
            {/if}
          </span>
          <span class="max-w-full truncate text-[10.5px] font-semibold leading-tight tracking-[0.01em]">
            {tabLookup.get(entry.id)?.label ?? entry.id}
          </span>
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </nav>
</div>

<style>
  /* 透镜完全覆盖期（data-gl-covering='1'）底层 DOM 标签退回中性色防双蓝重影；
     进入尾段交叉融合（data-gl-covering='0' 且 data-gl-active='1'）时零延迟恢复强调色，与 uFront 1:1 重合。 */
  :global(.mobile-bottom-dock-capsule .lg-seg-track[data-gl-covering='1']) .mobile-dock-tab-content,
  :global(
      .mobile-bottom-dock-capsule
        .lg-seg-track:has(button[data-preview='1'])
        button[data-preview='0']
    )
    .mobile-dock-tab-content {
    color: var(--color-studio-muted);
  }

  :global(.mobile-bottom-dock-capsule .lg-seg-track[data-gl-active='1']) .mobile-dock-tab-content {
    transition: none;
  }

  /* 与系统底部手势指示条保持清晰呼吸距离；消费 Android 原生注入的 --android-safe-bottom 且不与 env() 叠加双倍内边距 */
  .mobile-bottom-dock-anchor {
    bottom: max(
      14px,
      calc(max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px)) + 6px)
    );
  }

  :global(:root[data-os='android']) .mobile-bottom-dock-anchor {
    bottom: calc(
      max(12px, max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px))) + 10px
    );
  }

  /* 纯净 Apple 悬浮液态胶囊底栏：固定悬浮不承载页面纵向滚动，禁用原生手势劫持、长按选字与菜单。 */
  .mobile-bottom-dock-capsule {
    overflow: visible;
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
    background-color: color-mix(in oklab, #ffffff 78%, transparent);
    background-image: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.44) 0%,
      rgba(255, 255, 255, 0.08) 48%,
      transparent 100%
    );
    -webkit-backdrop-filter: blur(24px) saturate(180%) brightness(1.02);
    backdrop-filter: blur(24px) saturate(180%) brightness(1.02);
    border-color: rgba(17, 19, 24, 0.08);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.92),
      inset 0 -0.5px 0 0 rgba(17, 19, 24, 0.05),
      0 10px 28px -10px rgba(17, 19, 24, 0.13),
      0 2px 8px -2px rgba(17, 19, 24, 0.05);
  }

  :global(:root[data-glass-intensity='subtle']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, #ffffff 90%, transparent);
    -webkit-backdrop-filter: blur(16px) saturate(145%);
    backdrop-filter: blur(16px) saturate(145%);
  }

  :global(:root[data-glass-intensity='vivid']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, #ffffff 68%, transparent);
    -webkit-backdrop-filter: blur(28px) saturate(200%) brightness(1.04);
    backdrop-filter: blur(28px) saturate(200%) brightness(1.04);
  }

  :global(:root[data-scheme='dark']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, var(--color-studio-surface) 74%, transparent);
    background-image: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.14) 0%,
      rgba(255, 255, 255, 0.02) 45%,
      transparent 100%
    );
    -webkit-backdrop-filter: blur(24px) saturate(175%) brightness(1.04);
    backdrop-filter: blur(24px) saturate(175%) brightness(1.04);
    border-color: rgba(255, 255, 255, 0.13);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.22),
      inset 0 -0.5px 0 0 rgba(0, 0, 0, 0.34),
      0 12px 32px -10px rgba(0, 0, 0, 0.56),
      0 3px 10px -2px rgba(0, 0, 0, 0.3);
  }

  :global(:root[data-scheme='dark'][data-glass-intensity='subtle']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, var(--color-studio-surface) 88%, transparent);
  }

  :global(:root[data-scheme='dark'][data-glass-intensity='vivid']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, var(--color-studio-surface) 64%, transparent);
  }

  :global(:root[data-theme='vdsf-overdrive'][data-scheme='dark']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, #1c1532 74%, transparent);
    border-color: rgba(255, 255, 255, 0.14);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.22),
      inset 0 -0.5px 0 0 rgba(0, 0, 0, 0.38),
      0 12px 32px -10px rgba(3, 1, 10, 0.62),
      0 3px 10px -2px rgba(3, 1, 10, 0.34);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .mobile-bottom-dock-capsule {
      background-color: color-mix(in oklab, var(--color-studio-surface) 74%, transparent);
      background-image: linear-gradient(
        180deg,
        rgba(255, 255, 255, 0.14) 0%,
        rgba(255, 255, 255, 0.02) 45%,
        transparent 100%
      );
      -webkit-backdrop-filter: blur(24px) saturate(175%) brightness(1.04);
      backdrop-filter: blur(24px) saturate(175%) brightness(1.04);
      border-color: rgba(255, 255, 255, 0.13);
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.22),
        inset 0 -0.5px 0 0 rgba(0, 0, 0, 0.34),
        0 12px 32px -10px rgba(0, 0, 0, 0.56),
        0 3px 10px -2px rgba(0, 0, 0, 0.3);
    }
  }

  :global(:root[data-glass='frosted']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, var(--color-studio-panel) 90%, transparent);
    background-image: none;
    -webkit-backdrop-filter: blur(16px) saturate(135%);
    backdrop-filter: blur(16px) saturate(135%);
    border-color: var(--color-studio-border);
  }

  /* Android WebView 下限制大半径多遍 Kawase 模糊上限至 12px，大幅削减滚动期 GPU 填充率开销并保留磨砂通透感。 */
  :global(:root[data-os='android']) .mobile-bottom-dock-capsule {
    -webkit-backdrop-filter: blur(12px) saturate(150%);
    backdrop-filter: blur(12px) saturate(150%);
  }

  :global(:root[data-os='linux']) .mobile-bottom-dock-capsule {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    background-color: var(--color-studio-panel);
  }

  :global(:root[data-glass='off']) .mobile-bottom-dock-capsule {
    background-color: var(--color-studio-panel);
    background-image: none;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    border-color: var(--color-studio-border);
    box-shadow: 0 8px 22px -10px rgba(17, 19, 24, 0.16);
  }

  .mobile-bottom-dock-capsule.mobile-bottom-dock-locked {
    border-color: color-mix(in oklab, var(--color-accent-amber) 45%, transparent);
  }

  @media (prefers-reduced-transparency: reduce) {
    .mobile-bottom-dock-capsule,
    :global(:root[data-scheme]) .mobile-bottom-dock-capsule,
    :global(:root[data-theme]) .mobile-bottom-dock-capsule,
    :global(:root[data-glass]) .mobile-bottom-dock-capsule,
    :global(:root[data-glass-intensity]) .mobile-bottom-dock-capsule,
    :global(:root[data-os]) .mobile-bottom-dock-capsule {
      background-color: var(--color-studio-panel);
      background-image: none;
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
      border-color: var(--color-studio-border);
      box-shadow: 0 8px 22px -10px rgba(17, 19, 24, 0.2);
    }
  }
</style>
