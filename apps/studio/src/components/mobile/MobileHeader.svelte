<script lang="ts">
import { ChevronRight, Lock, ShieldCheck, WifiOff } from '@lucide/svelte';
import type { Snippet } from 'svelte';
import { getMessages } from '../../lib/i18n';
import { i18nStore } from '../../lib/stores';
import type { StudioLocale } from '../../lib/types';
import BrandMark from '../BrandMark.svelte';

export type MobileTrackTone = 'offline' | 'stock' | 'custom';

interface Props {
  title: string;
  connected: boolean;
  hasError?: boolean;
  trackLabel: string;
  trackTone?: MobileTrackTone;
  ledHex?: string;
  locale?: StudioLocale;
  statusAriaLabel?: string;
  onStatusClick?: () => void;
  trailing?: Snippet;
}

let {
  title,
  connected,
  hasError = false,
  trackLabel,
  trackTone,
  ledHex = 'var(--color-accent-amber)',
  locale,
  statusAriaLabel,
  onStatusClick,
  trailing,
}: Props = $props();

let resolvedLocale = $derived<StudioLocale>(locale ?? i18nStore.locale);
let mobileCopy = $derived(getMessages(resolvedLocale).common.mobile);
let resolvedTone = $derived<MobileTrackTone>(trackTone ?? (!connected ? 'offline' : 'custom'));
let dotState = $derived<'error' | 'online' | 'offline'>(
  hasError ? 'error' : connected ? 'online' : 'offline',
);
let connectionDotLabel = $derived.by(() => {
  if (dotState === 'error') return mobileCopy.statusDotError;
  return dotState === 'online' ? mobileCopy.statusDotOnline : mobileCopy.statusDotOffline;
});
let resolvedStatusAria = $derived(statusAriaLabel ?? mobileCopy.statusPillAriaLabel(trackLabel));
</script>

<header
  data-testid="mobile-header"
  class="mobile-header-bar mobile-header-glass sticky top-0 z-30 shrink-0"
>
  <div class="flex h-[54px] min-w-0 items-center justify-between gap-2.5">
    <!-- 左侧：24px 品牌标 + 当前页签导航标题 + 8px 在线状态点 -->
    <div class="flex min-w-0 items-center gap-2.5">
      <div class="shrink-0">
        <BrandMark size={24} {ledHex} />
      </div>
      <h1 class="truncate text-[17px] font-bold tracking-[-0.015em] text-studio-ink">
        {title}
      </h1>
      <span
        data-testid="mobile-header-status-dot"
        data-state={dotState}
        role="img"
        aria-label={connectionDotLabel}
        title={connectionDotLabel}
        class={`h-2 w-2 shrink-0 rounded-full ${
          dotState === 'error'
            ? 'bg-accent-rose'
            : dotState === 'online'
              ? 'mobile-header-dot-online bg-accent-emerald'
              : 'bg-studio-subtle'
        }`}
      ></span>
    </div>

    <!-- 右侧：纯净水晶状态胶囊（点击弹出状态详情 Sheet） -->
    <div class="flex shrink-0 items-center gap-1.5">
      {#if trailing}
        {@render trailing()}
      {/if}

      <button
        type="button"
        data-testid="mobile-header-status-pill"
        data-tone={resolvedTone}
        aria-label={resolvedStatusAria}
        onclick={onStatusClick}
        class="mobile-header-status-pill studio-focus-ring inline-flex min-h-[36px] max-w-[152px] min-w-[44px] cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-xs font-medium text-studio-ink transition-colors duration-150"
      >
        <span
          class={`inline-flex shrink-0 items-center justify-center ${
            resolvedTone === 'custom'
              ? 'text-accent-cyan'
              : resolvedTone === 'stock'
                ? 'text-accent-amber'
                : 'text-studio-muted'
          }`}
          aria-hidden="true"
        >
          {#if resolvedTone === 'offline'}
            <WifiOff class="h-3.5 w-3.5" />
          {:else if resolvedTone === 'custom'}
            <ShieldCheck class="h-3.5 w-3.5" />
          {:else}
            <Lock class="h-3.5 w-3.5" />
          {/if}
        </span>
        <span class="truncate leading-snug">{trackLabel}</span>
        {#if onStatusClick}
          <ChevronRight class="h-3 w-3 shrink-0 text-studio-subtle" aria-hidden="true" />
        {/if}
      </button>
    </div>
  </div>

  <div
    aria-hidden="true"
    data-testid="mobile-header-edge-fade"
    class="mobile-header-edge-fade pointer-events-none absolute inset-x-0 top-full h-3.5"
  ></div>
</header>

<style>
  .mobile-header-bar {
    padding-top: max(0.5rem, env(safe-area-inset-top, 0px), var(--android-safe-top, 0px));
    padding-left: max(1.125rem, env(safe-area-inset-left, 0px));
    padding-right: max(1.125rem, env(safe-area-inset-right, 0px));
  }

  .mobile-header-glass {
    background-color: color-mix(in oklab, var(--color-studio-bg) 82%, transparent);
    -webkit-backdrop-filter: blur(20px) saturate(180%);
    backdrop-filter: blur(20px) saturate(180%);
  }

  .mobile-header-edge-fade {
    background: linear-gradient(
      to bottom,
      color-mix(in oklab, var(--color-studio-bg) 86%, transparent) 0%,
      transparent 100%
    );
  }

  .mobile-header-dot-online {
    box-shadow: 0 0 8px color-mix(in oklab, var(--color-accent-emerald) 55%, transparent);
  }

  .mobile-header-status-pill {
    background-color: color-mix(in oklab, #ffffff 86%, transparent);
    border-color: rgba(17, 19, 24, 0.06);
    box-shadow:
      0 1px 4px rgba(17, 19, 24, 0.06),
      inset 0 1px 0 0 rgba(255, 255, 255, 0.85);
  }

  :global(:root[data-scheme='dark']) .mobile-header-status-pill {
    background-color: color-mix(in oklab, var(--color-studio-surface) 84%, transparent);
    border-color: rgba(255, 255, 255, 0.12);
    box-shadow:
      0 2px 6px rgba(0, 0, 0, 0.28),
      inset 0 1px 0 0 rgba(255, 255, 255, 0.14);
  }

  :global(:root[data-theme='vdsf-overdrive'][data-scheme='dark']) .mobile-header-status-pill {
    background-color: color-mix(in oklab, #201938 84%, transparent);
    border-color: rgba(255, 255, 255, 0.14);
    box-shadow:
      0 2px 6px rgba(3, 1, 10, 0.34),
      inset 0 1px 0 0 rgba(255, 255, 255, 0.14);
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-scheme])) .mobile-header-status-pill {
      background-color: color-mix(in oklab, var(--color-studio-surface) 84%, transparent);
      border-color: rgba(255, 255, 255, 0.12);
      box-shadow:
        0 2px 6px rgba(0, 0, 0, 0.28),
        inset 0 1px 0 0 rgba(255, 255, 255, 0.14);
    }
  }

  /* Android WebView 下限制顶栏高斯模糊半径上限至 12px，降低高速滚动期 Skia 多遍重模糊开销。 */
  :global(:root[data-os='android']) .mobile-header-glass {
    -webkit-backdrop-filter: blur(12px) saturate(150%);
    backdrop-filter: blur(12px) saturate(150%);
  }

  :global(:root[data-glass='off']) .mobile-header-glass,
  :global(:root[data-os='linux']) .mobile-header-glass {
    background-color: var(--color-studio-bg);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  :global(:root[data-glass='off']) .mobile-header-status-pill {
    background-color: var(--color-studio-panel);
    border-color: var(--color-studio-border);
    box-shadow: none;
  }

  @media (prefers-reduced-transparency: reduce) {
    .mobile-header-glass,
    :global(:root[data-os]) .mobile-header-glass {
      background-color: var(--color-studio-bg);
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
    }

    .mobile-header-status-pill,
    :global(:root[data-scheme]) .mobile-header-status-pill,
    :global(:root[data-theme]) .mobile-header-status-pill {
      background-color: var(--color-studio-panel);
      border-color: var(--color-studio-border);
      box-shadow: none;
    }
  }
</style>
