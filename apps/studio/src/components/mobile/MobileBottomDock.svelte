<script module lang="ts">
import type { MobileTabId } from '../../lib/platform-registry';

export interface MobileBottomDockTab {
  readonly id: MobileTabId;
  readonly iconKey: 'radio' | 'sliders' | 'cpu' | 'settings';
  readonly label: string;
  readonly disabled?: boolean;
}
</script>

<script lang="ts">
import { Cpu, Lock, Radio, Settings, Sliders } from '@lucide/svelte';
import { getMessages } from '../../lib/i18n';
import { MOBILE_TAB_REGISTRY } from '../../lib/platform-registry';
import {
  IDENTITY_TRACK_RUBBER_TRANSFORM,
  type TrackRubberTransform,
} from '../../lib/spring-physics';
import { i18nStore } from '../../lib/stores';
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

let resolvedAriaLabel = $derived(ariaLabel ?? localeCommon.mobile.bottomNavAriaLabel);

let resolvedLockedNotice = $derived(lockedNotice ?? localeCommon.notices.otaNavigationLocked);

let trackDeform = $state<TrackRubberTransform>({ ...IDENTITY_TRACK_RUBBER_TRANSFORM });
let hasTrackDeform = $derived(
  trackDeform.translateX !== 0 ||
    trackDeform.translateY !== 0 ||
    trackDeform.scaleX !== 1 ||
    trackDeform.scaleY !== 1,
);

function handleTrackDeform(next: TrackRubberTransform): void {
  trackDeform = locked ? { ...IDENTITY_TRACK_RUBBER_TRANSFORM } : next;
}

$effect(() => {
  if (locked) {
    trackDeform = { ...IDENTITY_TRACK_RUBBER_TRANSFORM };
  }
});

function handleSegmentChange(next: MobileTabId): void {
  if (locked) {
    onLockedAttempt?.();
    return;
  }
  onChange(next);
}

function handleDockPointerDown(): void {
  if (locked) {
    onLockedAttempt?.();
  }
}

let navEl = $state<HTMLElement | null>(null);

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
    style:transform={hasTrackDeform
      ? `translate3d(${trackDeform.translateX}px, ${trackDeform.translateY}px, 0) scaleX(${trackDeform.scaleX}) scaleY(${trackDeform.scaleY})`
      : undefined}
    style:transform-origin={hasTrackDeform ? trackDeform.origin : undefined}
    class={[
      'mobile-bottom-dock-capsule pointer-events-auto relative mx-3 w-[calc(100%-1.5rem)] max-w-[404px] rounded-full border p-1 min-[376px]:mx-4 min-[376px]:w-[calc(100%-2rem)]',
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
    {/if}

    <LiquidGlassSegment
      items={segmentItems}
      value={activeTab}
      orientation="horizontal"
      layout="equal"
      variant="dock"
      bare={true}
      role="navigation"
      ariaLabel={resolvedAriaLabel}
      accent="cyan"
      draggable={!locked}
      disabled={locked}
      slotName="mobile-bottom-dock"
      class="[--lg-seg-thumb-radius:9999px]"
      trackClass="gap-1"
      itemClass="flex min-h-[52px] min-w-[60px] flex-col items-center justify-center gap-0.5 rounded-full px-1.5 py-1.5 text-center"
      onTrackDeform={handleTrackDeform}
      onChange={handleSegmentChange}
    >
      {#snippet item({ item: entry, active, preview })}
        <span
          data-highlighted={!locked && (active || preview) ? '1' : '0'}
          class={`inline-flex flex-col items-center justify-center gap-0.5 leading-none transition-colors duration-150 ${
            locked
              ? 'text-studio-disabled'
              : active || preview
                ? 'text-accent-cyan'
                : 'text-studio-ink'
          }`}
        >
          {#if tabLookup.get(entry.id)?.iconKey === 'radio'}
            <Radio
              class="h-5 w-5 shrink-0"
              strokeWidth={!locked && (active || preview) ? 2.2 : 1.9}
              aria-hidden="true"
            />
          {:else if tabLookup.get(entry.id)?.iconKey === 'sliders'}
            <Sliders
              class="h-5 w-5 shrink-0"
              strokeWidth={!locked && (active || preview) ? 2.2 : 1.9}
              aria-hidden="true"
            />
          {:else if tabLookup.get(entry.id)?.iconKey === 'cpu'}
            <Cpu
              class="h-5 w-5 shrink-0"
              strokeWidth={!locked && (active || preview) ? 2.2 : 1.9}
              aria-hidden="true"
            />
          {:else}
            <Settings
              class="h-5 w-5 shrink-0"
              strokeWidth={!locked && (active || preview) ? 2.2 : 1.9}
              aria-hidden="true"
            />
          {/if}
          <span class="max-w-full truncate text-[10px] font-semibold leading-tight">
            {tabLookup.get(entry.id)?.label ?? entry.id}
          </span>
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </nav>
</div>

<style>
  .mobile-bottom-dock-anchor {
    bottom: max(12px, env(safe-area-inset-bottom));
  }

  /* 悬浮水晶药丸底栏：亮色高透白与无色 Fresnel 顶底高光边，允许内部液滴越出轨道膨起 */
  .mobile-bottom-dock-capsule {
    overflow: visible;
    touch-action: none;
    background-color: color-mix(in oklab, #ffffff 74%, transparent);
    background-image: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.52) 0%,
      rgba(255, 255, 255, 0.12) 48%,
      rgba(255, 255, 255, 0.02) 100%
    );
    -webkit-backdrop-filter: blur(28px) saturate(190%) brightness(1.03);
    backdrop-filter: blur(28px) saturate(190%) brightness(1.03);
    border-color: rgba(17, 19, 24, 0.06);
    box-shadow:
      inset 0 1px 0.5px 0 rgba(255, 255, 255, 0.92),
      inset 0 -0.5px 0 0 rgba(17, 19, 24, 0.05),
      0 14px 36px -10px rgba(17, 19, 24, 0.14),
      0 3px 10px -2px rgba(17, 19, 24, 0.06);
  }

  :global(:root[data-scheme='dark']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, var(--color-studio-surface) 70%, transparent);
    background-image: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.16) 0%,
      rgba(255, 255, 255, 0.03) 45%,
      transparent 100%
    );
    -webkit-backdrop-filter: blur(28px) saturate(185%) brightness(1.05);
    backdrop-filter: blur(28px) saturate(185%) brightness(1.05);
    border-color: rgba(255, 255, 255, 0.12);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.24),
      inset 0 -1px 0 0 rgba(0, 0, 0, 0.35),
      0 16px 40px -10px rgba(0, 0, 0, 0.62),
      0 4px 12px -2px rgba(0, 0, 0, 0.34);
  }

  :global(:root[data-theme='vdsf-overdrive'][data-scheme='dark']) .mobile-bottom-dock-capsule {
    background-color: color-mix(in oklab, #1c1532 70%, transparent);
    border-color: rgba(255, 255, 255, 0.14);
    box-shadow:
      inset 0 1px 0 0 rgba(255, 255, 255, 0.24),
      inset 0 -1px 0 0 rgba(0, 0, 0, 0.38),
      0 16px 40px -10px rgba(3, 1, 10, 0.68),
      0 4px 12px -2px rgba(3, 1, 10, 0.38);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .mobile-bottom-dock-capsule {
      background-color: color-mix(in oklab, var(--color-studio-surface) 70%, transparent);
      background-image: linear-gradient(
        180deg,
        rgba(255, 255, 255, 0.16) 0%,
        rgba(255, 255, 255, 0.03) 45%,
        transparent 100%
      );
      -webkit-backdrop-filter: blur(28px) saturate(185%) brightness(1.05);
      backdrop-filter: blur(28px) saturate(185%) brightness(1.05);
      border-color: rgba(255, 255, 255, 0.12);
      box-shadow:
        inset 0 1px 0 0 rgba(255, 255, 255, 0.24),
        inset 0 -1px 0 0 rgba(0, 0, 0, 0.35),
        0 16px 40px -10px rgba(0, 0, 0, 0.62),
        0 4px 12px -2px rgba(0, 0, 0, 0.34);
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
    box-shadow: 0 10px 26px -10px rgba(17, 19, 24, 0.18);
  }

  .mobile-bottom-dock-capsule.mobile-bottom-dock-locked {
    border-color: color-mix(in oklab, var(--color-accent-amber) 45%, transparent);
  }

  @media (prefers-reduced-transparency: reduce) {
    .mobile-bottom-dock-capsule,
    :global(:root[data-scheme]) .mobile-bottom-dock-capsule,
    :global(:root[data-theme]) .mobile-bottom-dock-capsule,
    :global(:root[data-glass]) .mobile-bottom-dock-capsule,
    :global(:root[data-os]) .mobile-bottom-dock-capsule {
      background-color: var(--color-studio-panel);
      background-image: none;
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
      border-color: var(--color-studio-border);
      box-shadow: 0 10px 26px -10px rgba(17, 19, 24, 0.22);
    }
  }
</style>
