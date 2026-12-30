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
import { MOBILE_TAB_REGISTRY } from '../../lib/platform-registry';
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

const DEFAULT_TAB_LABELS: Readonly<Record<StudioLocale, Readonly<Record<MobileTabId, string>>>> = {
  'zh-CN': {
    console: '主控台',
    eq_community: '调音社区',
    device_hub: '灯光固件',
    settings: '设置',
  },
  'en-US': {
    console: 'Console',
    eq_community: 'EQ & Hub',
    device_hub: 'Device',
    settings: 'Settings',
  },
};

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

let resolvedTabs = $derived<readonly MobileBottomDockTab[]>(
  tabs && tabs.length > 0
    ? tabs
    : MOBILE_TAB_REGISTRY.map((tab) => ({
        id: tab.id,
        iconKey: tab.iconKey,
        label: DEFAULT_TAB_LABELS[resolvedLocale][tab.id],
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

let resolvedAriaLabel = $derived(
  ariaLabel ??
    (resolvedLocale === 'en-US' ? 'Primary mobile navigation' : '移动端底部主导航'),
);

let resolvedLockedNotice = $derived(
  lockedNotice ??
    (resolvedLocale === 'en-US'
      ? 'Navigation locked during firmware update'
      : '固件升级进行中，暂不支持切换页面'),
);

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
    aria-label={resolvedAriaLabel}
    onpointerdown={handleDockPointerDown}
    class={[
      'mobile-bottom-dock-capsule studio-surface-glass studio-glass-floating pointer-events-auto mx-3.5 w-full max-w-[460px] rounded-[26px] border px-1.5 py-1 backdrop-blur-2xl saturate-150',
      locked ? 'border-accent-amber/45' : 'border-studio-border/80',
    ]}
  >
    {#if locked}
      <div
        data-testid="mobile-bottom-nav-lock-banner"
        role="status"
        class="mb-1 flex items-center justify-center gap-1.5 rounded-full bg-accent-amber/12 px-2.5 py-0.5 text-[10.5px] font-medium text-accent-amber"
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
      bare={true}
      role="navigation"
      ariaLabel={resolvedAriaLabel}
      accent="cyan"
      draggable={!locked}
      disabled={locked}
      slotName="mobile-bottom-dock"
      class="[--lg-seg-thumb-radius:20px]"
      trackClass="gap-1"
      itemClass="flex min-h-[48px] min-w-[64px] flex-col items-center justify-center gap-0.5 rounded-[20px] px-1.5 py-1.5 text-center"
      onChange={handleSegmentChange}
    >
      {#snippet item({ item: entry, active })}
        <span
          class={`inline-flex flex-col items-center justify-center gap-0.5 leading-none ${
            locked
              ? 'text-studio-disabled'
              : active
                ? 'font-semibold text-accent-cyan'
                : 'text-studio-muted'
          }`}
        >
          {#if tabLookup.get(entry.id)?.iconKey === 'radio'}
            <Radio class="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
          {:else if tabLookup.get(entry.id)?.iconKey === 'sliders'}
            <Sliders class="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
          {:else if tabLookup.get(entry.id)?.iconKey === 'cpu'}
            <Cpu class="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
          {:else}
            <Settings class="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
          {/if}
          <span class="max-w-full truncate text-[10.5px] leading-tight">
            {tabLookup.get(entry.id)?.label ?? entry.id}
          </span>
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </nav>
</div>

<style>
  .mobile-bottom-dock-anchor {
    bottom: max(10px, env(safe-area-inset-bottom));
  }

  .mobile-bottom-dock-capsule {
    box-shadow:
      var(--lg-fresnel-inset),
      0 14px 32px -12px color-mix(in oklab, var(--color-studio-ink) 24%, transparent);
  }
</style>
