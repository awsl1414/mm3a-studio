<script lang="ts">
import { ArrowDownToLine, Menu, Monitor, Moon, Sun, X } from '@lucide/svelte';
import { untrack } from 'svelte';
import { NAV_LINKS, pickText, REPO_URL } from '../lib/site-data';
import { scheduleFastDom } from '../lib/site-motion';
import { type AppearanceMode, type SiteLocale, siteState } from '../lib/site-state.svelte';
import BrandMark from './BrandMark.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

let mobileMenuOpen = $state(false);
let activeSection = $state<string>('');
let headerEl = $state<HTMLElement | null>(null);
let scrollProgressEl = $state<HTMLElement | null>(null);

const SCROLL_KEYS = new Set(['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' ']);

// 点击顶栏锚点后锁定 Scroll-Spy 至 scrollend（含空闲防抖与硬上限），防止长距离平滑滚动途经段落来回折返
let isSpyLocked = false;
let spyIdleTimer = 0;
let spyCapTimer = 0;
let syncScrollNow: (() => void) | null = null;

function clearSpyTimers() {
  if (typeof window === 'undefined') {
    spyIdleTimer = 0;
    spyCapTimer = 0;
    return;
  }
  if (spyIdleTimer !== 0) {
    window.clearTimeout(spyIdleTimer);
    spyIdleTimer = 0;
  }
  if (spyCapTimer !== 0) {
    window.clearTimeout(spyCapTimer);
    spyCapTimer = 0;
  }
}

function unlockScrollSpy(resync = false) {
  if (!isSpyLocked && spyIdleTimer === 0 && spyCapTimer === 0) {
    return;
  }
  isSpyLocked = false;
  clearSpyTimers();
  if (resync && syncScrollNow) {
    syncScrollNow();
  }
}

function scheduleIdleUnlock() {
  if (typeof window === 'undefined') {
    return;
  }
  if (spyIdleTimer !== 0) {
    window.clearTimeout(spyIdleTimer);
  }
  spyIdleTimer = window.setTimeout(() => {
    spyIdleTimer = 0;
    unlockScrollSpy(true);
  }, 180);
}

function lockScrollSpy(nextSection: string) {
  activeSection = nextSection;
  isSpyLocked = true;
  clearSpyTimers();
  if (typeof window !== 'undefined') {
    scheduleIdleUnlock();
    spyCapTimer = window.setTimeout(() => {
      spyCapTimer = 0;
      unlockScrollSpy(true);
    }, 2200);
  }
}

let isZh = $derived(siteState.locale === 'zh-CN');

let navOptions = $derived<readonly SpringSegmentOption<string>[]>(
  NAV_LINKS.map((item) => ({
    value: item.href,
    href: item.href,
    label: pickText(item.label, siteState.locale),
  })),
);

let localeOptions = $derived<readonly SpringSegmentOption<SiteLocale>[]>([
  { value: 'zh-CN', label: '中', ariaLabel: '切换为简体中文', title: '简体中文' },
  { value: 'en-US', label: 'EN', ariaLabel: 'Switch to English', title: 'English' },
]);

let appearanceOptions = $derived<readonly SpringSegmentOption<AppearanceMode>[]>([
  {
    value: 'light',
    label: 'light',
    ariaLabel: isZh ? '浅色' : 'Light',
    title: isZh ? '浅色' : 'Light',
  },
  {
    value: 'system',
    label: 'system',
    ariaLabel: isZh ? '跟随系统' : 'System',
    title: isZh ? '跟随系统' : 'System',
  },
  {
    value: 'dark',
    label: 'dark',
    ariaLabel: isZh ? '深色' : 'Dark',
    title: isZh ? '深色' : 'Dark',
  },
]);

// 滚动进度条与 Scroll-Spy 节流同步（单一 rAF 合并，仅写 GPU scaleX）
$effect(() => {
  if (typeof window === 'undefined') {
    return;
  }

  const sectionIds = NAV_LINKS.map((item) => item.href.slice(1));
  let sectionTops: Array<{ href: string; top: number }> = [];
  let maxScroll = 1;
  let rafId = 0;

  const measureGeometry = () => {
    const scrollY = window.scrollY;
    maxScroll = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
    sectionTops = sectionIds
      .map((id) => {
        const el = document.getElementById(id);
        if (!el) return null;
        return { href: `#${id}`, top: el.getBoundingClientRect().top + scrollY };
      })
      .filter((item): item is { href: string; top: number } => item !== null);
  };

  const syncScrollState = () => {
    rafId = 0;
    // 异步分批挂载的折线以下区块尚未全量入表时自动重测，防止早期缓存缺失锚点
    if (sectionTops.length < sectionIds.length) {
      measureGeometry();
    }
    const y = window.scrollY;
    const progress = Math.max(0, Math.min(1, y / maxScroll));
    if (scrollProgressEl) {
      scrollProgressEl.style.transform = `scaleX(${progress.toFixed(4)})`;
    }

    if (isSpyLocked || sectionTops.length === 0) {
      return;
    }

    // 底部触底直接锁定最后一个段落，确保短页尾也能滑至问答
    if (y + window.innerHeight >= document.documentElement.scrollHeight - 40) {
      activeSection = sectionTops[sectionTops.length - 1].href;
      return;
    }

    // 以顶栏下方约 34% 主视区位置为探针（兼顾各区块 py-28 留白与任意视口高度），让高亮始终对齐当前主视野区块
    const headerH = headerEl?.offsetHeight ?? 64;
    const probeOffset =
      headerH + Math.min(260, Math.max(120, Math.round((window.innerHeight - headerH) * 0.34)));
    const probeY = y + probeOffset;
    let current = '';
    for (const sec of sectionTops) {
      if (probeY >= sec.top) {
        current = sec.href;
      }
    }
    if (current !== activeSection) {
      activeSection = current;
    }
  };

  const onScroll = () => {
    if (isSpyLocked) {
      scheduleIdleUnlock();
    }
    if (rafId === 0) {
      rafId = window.requestAnimationFrame(syncScrollState);
    }
  };

  const onScrollEnd = () => {
    if (isSpyLocked) {
      unlockScrollSpy(true);
    }
  };

  const onUserScrollIntent = () => {
    if (isSpyLocked) {
      unlockScrollSpy(false);
    }
  };

  const onPointerDown = (event: PointerEvent) => {
    if (!isSpyLocked) {
      return;
    }
    if (event.target instanceof Node && headerEl?.contains(event.target)) {
      return;
    }
    unlockScrollSpy(false);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (!isSpyLocked || !SCROLL_KEYS.has(event.key)) {
      return;
    }
    if (
      event.key === ' ' &&
      event.target instanceof HTMLElement &&
      event.target.closest('a, button, input, textarea, select')
    ) {
      return;
    }
    unlockScrollSpy(false);
  };

  const onResize = () => {
    measureGeometry();
    onScroll();
  };

  syncScrollNow = syncScrollState;
  // 初次同步经 FastDOM 与其他分段器共享单次布局读取，避免挂载期连续同步回流
  const cancelInitialMeasure = scheduleFastDom(measureGeometry, () => untrack(syncScrollState));

  const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(onResize) : null;
  ro?.observe(document.body);
  ro?.observe(document.documentElement);

  let fontsCancelled = false;
  if ('fonts' in document) {
    void document.fonts.ready.then(() => {
      if (!fontsCancelled) {
        onResize();
      }
    });
  }

  window.addEventListener('scroll', onScroll, { passive: true });
  window.addEventListener('scrollend', onScrollEnd, { passive: true });
  window.addEventListener('resize', onResize, { passive: true });
  window.addEventListener('wheel', onUserScrollIntent, { passive: true });
  window.addEventListener('touchmove', onUserScrollIntent, { passive: true });
  window.addEventListener('pointerdown', onPointerDown, { passive: true });
  window.addEventListener('keydown', onKeyDown);

  return () => {
    fontsCancelled = true;
    cancelInitialMeasure();
    syncScrollNow = null;
    if (rafId !== 0) {
      window.cancelAnimationFrame(rafId);
    }
    isSpyLocked = false;
    clearSpyTimers();
    ro?.disconnect();
    window.removeEventListener('scroll', onScroll);
    window.removeEventListener('scrollend', onScrollEnd);
    window.removeEventListener('resize', onResize);
    window.removeEventListener('wheel', onUserScrollIntent);
    window.removeEventListener('touchmove', onUserScrollIntent);
    window.removeEventListener('pointerdown', onPointerDown);
    window.removeEventListener('keydown', onKeyDown);
  };
});

function closeMenu() {
  mobileMenuOpen = false;
}

function handleWindowKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && mobileMenuOpen) {
    mobileMenuOpen = false;
  }
}
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<header bind:this={headerEl} class="site-header sticky top-0 z-50 border-b border-[var(--border)]">
  <div class="relative">
    <div class="mx-auto flex h-16 max-w-[1200px] items-center justify-between gap-3 px-4 sm:px-6 lg:px-8">
      <a
        href="#top"
        onclick={() => {
          lockScrollSpy('');
          closeMenu();
        }}
        class="pressable flex shrink-0 items-center gap-2.5 rounded-lg py-1 text-[var(--ink)] no-underline"
        aria-label="MM3A Studio Home"
      >
        <BrandMark size={30} />
        <span class="text-[0.95rem] font-semibold tracking-tight">MM3A Studio</span>
      </a>

      <!-- 弹性液态玻璃滚动追踪导航条 -->
      <div class="hidden lg:block">
        <SiteSpringSegment
          options={navOptions}
          value={activeSection}
          onchange={(href) => lockScrollSpy(href)}
          role="navigation"
          variant="nav"
          ariaLabel={isZh ? '主导航' : 'Primary navigation'}
          containerClass="rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] p-1 gap-0.5"
          itemClass="rounded-full px-2.5 py-1.5 text-[13px] font-medium whitespace-nowrap xl:px-3.5 xl:text-sm"
        >
        {#snippet item(opt, active)}
          <span class="stable-inline-stack relative z-10 justify-items-center">
            <span class="stable-stack-item font-semibold" data-active="false" aria-hidden="true">
              {opt.label}
            </span>
            <span
              class={[
                'stable-stack-item transition-colors duration-150',
                active ? 'text-[var(--ink)] font-semibold' : 'text-[var(--ink-secondary)]',
              ]}
              data-active="true"
            >
              {opt.label}
            </span>
          </span>
        {/snippet}
      </SiteSpringSegment>
    </div>

    <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
      <!-- 语言弹性分段滑块（中 / EN） -->
      <SiteSpringSegment
        options={localeOptions}
        value={siteState.locale}
        onchange={(next) => siteState.setLocale(next)}
        role="group"
        variant="compact"
        ariaLabel={isZh ? '界面语言' : 'Language'}
        containerClass="h-9 rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] p-[3px]"
        itemClass="inline-flex h-7 w-8 items-center justify-center rounded-full text-xs font-medium"
      >
        {#snippet item(opt, active)}
          <span class="stable-inline-stack relative z-10 justify-items-center">
            <span class="stable-stack-item font-semibold" data-active="false" aria-hidden="true">
              {opt.label}
            </span>
            <span
              class={[
                'stable-stack-item',
                active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-muted)]',
              ]}
              data-active="true"
            >
              {opt.label}
            </span>
          </span>
        {/snippet}
      </SiteSpringSegment>

      <!-- 外观弹性分段滑块（浅 / 自动 / 深） -->
      <SiteSpringSegment
        options={appearanceOptions}
        value={siteState.appearance}
        onchange={(mode) => siteState.setAppearance(mode)}
        role="group"
        variant="compact"
        ariaLabel={isZh ? '外观模式' : 'Appearance mode'}
        containerClass="h-9 rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] p-[3px]"
        itemClass="inline-flex h-7 w-7 items-center justify-center rounded-full"
      >
        {#snippet item(opt, active)}
          <span class={['relative z-10 inline-flex', active ? 'text-[var(--ink)]' : 'text-[var(--ink-muted)]']}>
            {#if opt.value === 'light'}
              <Sun size={14} aria-hidden="true" />
            {:else if opt.value === 'system'}
              <Monitor size={14} aria-hidden="true" />
            {:else}
              <Moon size={14} aria-hidden="true" />
            {/if}
          </span>
        {/snippet}
      </SiteSpringSegment>

      <div class="hidden sm:inline-flex">
        <SiteTactileButton
          href={REPO_URL}
          target="_blank"
          rel="noopener noreferrer"
          variant="secondary"
          size="sm"
          ariaLabel="GitHub Repository"
          className="w-[92px]"
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
            <path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.11.79-.25.79-.56 0-.28-.01-1.02-.02-2-3.2.7-3.88-1.54-3.88-1.54-.52-1.33-1.28-1.68-1.28-1.68-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.76 2.7 1.25 3.36.96.1-.75.4-1.25.73-1.54-2.55-.29-5.24-1.28-5.24-5.68 0-1.25.45-2.28 1.19-3.08-.12-.29-.52-1.46.11-3.04 0 0 .97-.31 3.18 1.18a11.08 11.08 0 0 1 5.78 0c2.21-1.49 3.18-1.18 3.18-1.18.63 1.58.23 2.75.11 3.04.74.8 1.19 1.83 1.19 3.08 0 4.41-2.7 5.39-5.27 5.67.42.36.79 1.06.79 2.14 0 1.55-.01 2.79-.01 3.17 0 .31.21.67.8.56A11.51 11.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z" />
          </svg>
          <span>GitHub</span>
        </SiteTactileButton>
      </div>

      <div class="hidden xl:inline-flex">
        <SiteTactileButton href="#download" variant="primary" size="sm" iconMotion="download">
          <ArrowDownToLine size={13} aria-hidden="true" />
          <span class="stable-inline-stack justify-items-center">
            <span class="stable-stack-item" data-active={isZh ? 'true' : 'false'}>下载</span>
            <span class="stable-stack-item" data-active={isZh ? 'false' : 'true'}>Get</span>
          </span>
        </SiteTactileButton>
      </div>

      <button
        type="button"
        onclick={() => (mobileMenuOpen = !mobileMenuOpen)}
        class="pressable inline-flex h-9 w-9 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--surface)] text-[var(--ink)] lg:hidden"
        aria-expanded={mobileMenuOpen}
        aria-controls="mobile-nav-drawer"
        aria-label={isZh ? '打开导航菜单' : 'Toggle navigation menu'}
      >
        {#if mobileMenuOpen}
          <X size={17} aria-hidden="true" />
        {:else}
          <Menu size={17} aria-hidden="true" />
        {/if}
      </button>
    </div>
  </div>

    <!-- 顶栏底缘 2px 光学阅读进度条（固定贴合 64px 顶栏底边，纯 GPU scaleX） -->
    <div class="pointer-events-none absolute right-0 bottom-0 left-0 h-[2px] overflow-hidden" aria-hidden="true">
      <div
        bind:this={scrollProgressEl}
        data-scroll-progress
        class="scroll-progress-bar h-full w-full"
      ></div>
    </div>
  </div>

  {#if mobileMenuOpen}
    <button
      type="button"
      tabindex="-1"
      aria-label={isZh ? '关闭导航菜单' : 'Close navigation menu'}
      onclick={closeMenu}
      class="mobile-drawer-scrim fixed inset-x-0 top-16 bottom-0 z-40 border-0 lg:hidden"
    ></button>
    <div
      id="mobile-nav-drawer"
      class="mobile-nav-drawer absolute inset-x-0 top-full z-50 border-b border-[var(--border)] bg-[var(--surface)] px-4 py-3 shadow-xl lg:hidden"
    >
      <nav class="flex flex-col gap-1">
        {#each NAV_LINKS as item (item.href)}
          <a
            href={item.href}
            onclick={() => {
              lockScrollSpy(item.href);
              closeMenu();
            }}
            class={[
              'rounded-xl px-3 py-2.5 text-sm font-medium no-underline',
              activeSection === item.href
                ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'text-[var(--ink)] hover:bg-[var(--bg-subtle)]',
            ]}
          >
            {pickText(item.label, siteState.locale)}
          </a>
        {/each}
        <a
          href={REPO_URL}
          target="_blank"
          rel="noopener noreferrer"
          onclick={closeMenu}
          class="mt-1 flex items-center gap-2 rounded-xl border border-[var(--border)] px-3 py-2.5 text-sm font-medium text-[var(--ink)] no-underline"
        >
          <svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
            <path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.11.79-.25.79-.56 0-.28-.01-1.02-.02-2-3.2.7-3.88-1.54-3.88-1.54-.52-1.33-1.28-1.68-1.28-1.68-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.76 2.7 1.25 3.36.96.1-.75.4-1.25.73-1.54-2.55-.29-5.24-1.28-5.24-5.68 0-1.25.45-2.28 1.19-3.08-.12-.29-.52-1.46.11-3.04 0 0 .97-.31 3.18 1.18a11.08 11.08 0 0 1 5.78 0c2.21-1.49 3.18-1.18 3.18-1.18.63 1.58.23 2.75.11 3.04.74.8 1.19 1.83 1.19 3.08 0 4.41-2.7 5.39-5.27 5.67.42.36.79 1.06.79 2.14 0 1.55-.01 2.79-.01 3.17 0 .31.21.67.8.56A11.51 11.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z" />
          </svg>
          <span>GitHub · awsl1414/mm3a-studio</span>
        </a>
      </nav>
    </div>
  {/if}
</header>

<style>
  .site-header {
    background-color: var(--surface-glass);
    backdrop-filter: blur(22px) saturate(180%);
    -webkit-backdrop-filter: blur(22px) saturate(180%);
  }

  .scroll-progress-bar {
    transform-origin: left center;
    transform: scaleX(0);
    will-change: transform;
    background: linear-gradient(90deg, var(--accent), var(--warm));
    box-shadow: 0 0 10px var(--accent-ring);
  }

  @keyframes drawer-scrim-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  @keyframes drawer-panel-in {
    from {
      opacity: 0;
      transform: translate3d(0, -10px, 0);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0);
    }
  }

  .mobile-drawer-scrim {
    background-color: rgba(11, 14, 20, 0.32);
    backdrop-filter: blur(3px);
    -webkit-backdrop-filter: blur(3px);
    animation: drawer-scrim-in 180ms var(--ease-out) both;
  }

  .mobile-nav-drawer {
    animation: drawer-panel-in 220ms var(--ease-out) both;
  }

  @media (prefers-reduced-motion: reduce) {
    .mobile-drawer-scrim,
    .mobile-nav-drawer {
      animation: none;
    }
  }
</style>
