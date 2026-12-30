<script lang="ts">
import { ChevronRight, Lock, ShieldCheck, WifiOff } from '@lucide/svelte';
import type { Snippet } from 'svelte';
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
let resolvedTone = $derived<MobileTrackTone>(trackTone ?? (!connected ? 'offline' : 'custom'));
let dotState = $derived<'error' | 'online' | 'offline'>(
  hasError ? 'error' : connected ? 'online' : 'offline',
);
let connectionDotLabel = $derived.by(() => {
  if (resolvedLocale === 'en-US') {
    if (dotState === 'error') return 'Device error';
    return dotState === 'online' ? 'Device connected' : 'Device offline';
  }
  if (dotState === 'error') return '设备状态异常';
  return dotState === 'online' ? '设备已连接' : '设备未连接';
});
let resolvedStatusAria = $derived(
  statusAriaLabel ??
    (resolvedLocale === 'en-US'
      ? `View connection and firmware details: ${trackLabel}`
      : `查看连接与固件状态详情：${trackLabel}`),
);
</script>

<header
  data-testid="mobile-header"
  class="mobile-header-bar studio-glass-chrome sticky top-0 z-30 shrink-0 border-b border-studio-border-soft/85"
>
  <div class="flex h-[52px] min-w-0 items-center justify-between gap-2">
    <!-- 左侧：24px 品牌标 + 当前页签短标题 + 8px 在线状态点 -->
    <div class="flex min-w-0 items-center gap-2">
      <div class="shrink-0">
        <BrandMark size={24} {ledHex} />
      </div>
      <h1 class="truncate text-sm font-bold tracking-tight text-studio-ink">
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
              ? 'bg-accent-emerald'
              : 'bg-studio-subtle'
        }`}
      ></span>
    </div>

    <!-- 右侧：紧凑轨道状态胶囊（点击弹出状态详情 Sheet） -->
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
        class={[
          'mobile-header-pill studio-glass-pill studio-focus-ring inline-flex min-h-[36px] max-w-[152px] min-w-[44px] cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-xs font-medium text-studio-ink transition-colors',
          resolvedTone === 'custom'
            ? 'border-accent-cyan/40'
            : resolvedTone === 'stock'
              ? 'border-accent-amber/40'
              : 'border-studio-border/80',
        ]}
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
        <span class="truncate leading-none">{trackLabel}</span>
        {#if onStatusClick}
          <ChevronRight class="h-3 w-3 shrink-0 text-studio-subtle" aria-hidden="true" />
        {/if}
      </button>
    </div>
  </div>
</header>

<style>
  .mobile-header-bar {
    padding-top: max(0.5rem, env(safe-area-inset-top));
    padding-left: max(1rem, env(safe-area-inset-left));
    padding-right: max(1rem, env(safe-area-inset-right));
  }
</style>
