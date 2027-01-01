<script lang="ts">
import {
  ArrowDownToLine,
  ArrowLeft,
  ArrowUpRight,
  Check,
  FlaskConical,
  Gauge,
  Layers,
  Menu,
  Monitor,
  Moon,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Sun,
  X,
} from '@lucide/svelte';
import { untrack } from 'svelte';
import BrandMark from './components/BrandMark.svelte';
import SiteSpringSegment, {
  type SpringSegmentOption,
} from './components/ui/SiteSpringSegment.svelte';
import SiteTactileButton from './components/ui/SiteTactileButton.svelte';
import {
  type CompareCategoryId,
  FULL_COMPARE_CATEGORIES,
  FULL_TRACKS,
  type FullCompareCell,
} from './lib/compare-data';
import {
  DOCS_FEATURE_URL,
  DOCS_SPEC_URL,
  MOONDROP_HUB_URL,
  pickText,
  RELEASES_ALL_URL,
  RELEASES_URL,
  REPO_URL,
} from './lib/site-data';
import { scheduleFastDom, scrollReveal, spotlightCard } from './lib/site-motion';
import { type AppearanceMode, type SiteLocale, siteState } from './lib/site-state.svelte';

let isZh = $derived(siteState.locale === 'zh-CN');
let mobileMenuOpen = $state(false);
let activeCategory = $state<string>(`#${FULL_COMPARE_CATEGORIES[0].anchor}`);
let headerEl = $state<HTMLElement | null>(null);
let scrollProgressEl = $state<HTMLElement | null>(null);

const SCROLL_KEYS = new Set(['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' ']);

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

function lockScrollSpy(nextAnchor: string) {
  activeCategory = nextAnchor;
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

const CATEGORY_ICONS: Record<CompareCategoryId, typeof Layers> = {
  platforms: Layers,
  acoustics: SlidersHorizontal,
  hardware: Gauge,
  community: Sparkles,
  safety: ShieldCheck,
};

const CATEGORY_SECTIONS = FULL_COMPARE_CATEGORIES.map((cat) => ({
  cat,
  Icon: CATEGORY_ICONS[cat.id],
}));

let navOptions = $derived<readonly SpringSegmentOption<string>[]>(
  FULL_COMPARE_CATEGORIES.map((cat) => ({
    value: `#${cat.anchor}`,
    href: `#${cat.anchor}`,
    label: pickText(cat.navLabel, siteState.locale),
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

$effect(() => {
  if (typeof window === 'undefined') {
    return;
  }

  const sectionIds = FULL_COMPARE_CATEGORIES.map((cat) => cat.anchor);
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
    const y = window.scrollY;
    const progress = Math.max(0, Math.min(1, y / maxScroll));
    if (scrollProgressEl) {
      scrollProgressEl.style.transform = `scaleX(${progress.toFixed(4)})`;
    }

    if (isSpyLocked || sectionTops.length === 0) {
      return;
    }

    if (y + window.innerHeight >= document.documentElement.scrollHeight - 40) {
      activeCategory = sectionTops[sectionTops.length - 1].href;
      return;
    }

    const headerH = headerEl?.offsetHeight ?? 64;
    const probeOffset =
      headerH + Math.min(240, Math.max(120, Math.round((window.innerHeight - headerH) * 0.32)));
    const probeY = y + probeOffset;
    let current = sectionTops[0].href;
    for (const sec of sectionTops) {
      if (probeY >= sec.top) {
        current = sec.href;
      }
    }
    if (current !== activeCategory) {
      activeCategory = current;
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
    if (!isSpyLocked) return;
    if (event.target instanceof Node && headerEl?.contains(event.target)) return;
    unlockScrollSpy(false);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (!isSpyLocked || !SCROLL_KEYS.has(event.key)) return;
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

{#snippet renderCell(cell: FullCompareCell)}
  {#if cell.tone === 'none'}
    <span class="text-[var(--ink-muted)]/70">{pickText(cell.text, siteState.locale)}</span>
  {:else if cell.tone === 'muted'}
    <span class="text-[var(--ink-muted)]">{pickText(cell.text, siteState.locale)}</span>
  {:else if cell.tone === 'accent'}
    <span class="inline-flex items-start gap-1.5 font-medium text-[var(--ink)]">
      <span
        class="mt-0.5 inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[var(--accent-soft)] text-[var(--accent)]"
        aria-hidden="true"
      >
        <Check size={11} strokeWidth={2.7} />
      </span>
      <span>{pickText(cell.text, siteState.locale)}</span>
    </span>
  {:else if cell.tone === 'labs'}
    <span class="inline-flex items-start gap-1.5 font-medium text-[var(--warm)]">
      <FlaskConical size={13} class="mt-0.5 shrink-0" aria-hidden="true" />
      <span>{pickText(cell.text, siteState.locale)}</span>
    </span>
  {:else}
    <span class="inline-flex items-start gap-1.5 text-[var(--ink-secondary)]">
      <Check size={13} strokeWidth={2.4} class="mt-0.5 shrink-0 text-[var(--safe)]" aria-hidden="true" />
      <span>{pickText(cell.text, siteState.locale)}</span>
    </span>
  {/if}
{/snippet}

<div class="min-h-screen bg-[var(--bg)] text-[var(--ink)]">
  <!-- 顶部清爽液态玻璃粘性导航栏 -->
  <header bind:this={headerEl} class="compare-header sticky top-0 z-50 border-b border-[var(--border)]">
    <div class="relative">
      <div
        class="mx-auto flex h-16 max-w-[1200px] items-center justify-between gap-2.5 px-4 sm:px-6 lg:px-8"
      >
        <div class="flex min-w-0 items-center gap-2 sm:gap-3">
          <a
            href="./"
            class="pressable inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 text-xs font-semibold text-[var(--ink)] no-underline hover:border-[var(--border-strong)]"
          >
            <ArrowLeft size={14} aria-hidden="true" />
            <span class="stable-inline-stack justify-items-start">
              <span class="stable-stack-item" data-active={isZh ? 'true' : 'false'}>返回首页</span>
              <span class="stable-stack-item" data-active={isZh ? 'false' : 'true'}>Home</span>
            </span>
          </a>

          <a
            href="./"
            class="pressable hidden items-center gap-2 rounded-lg py-1 text-[var(--ink)] no-underline sm:inline-flex"
            aria-label="MM3A Studio Home"
          >
            <BrandMark size={26} />
            <span class="text-sm font-semibold tracking-tight">MM3A Studio</span>
          </a>
        </div>

        <!-- 桌面端 5 分类锚点弹性滑块 -->
        <div class="hidden lg:block">
          <SiteSpringSegment
            options={navOptions}
            value={activeCategory}
            onchange={(href) => lockScrollSpy(href)}
            role="navigation"
            variant="nav"
            ariaLabel={isZh ? '对比分类导航' : 'Comparison sections'}
            containerClass="rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] p-1 gap-0.5"
            itemClass="rounded-full px-2.5 py-1.5 text-[13px] font-medium whitespace-nowrap xl:px-3.5"
          >
            {#snippet item(opt, active)}
              <span class="stable-inline-stack relative z-10 justify-items-center">
                <span class="stable-stack-item font-semibold" data-active="false" aria-hidden="true">
                  {opt.label}
                </span>
                <span
                  class={[
                    'stable-stack-item transition-colors duration-150',
                    active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]',
                  ]}
                  data-active="true"
                >
                  {opt.label}
                </span>
              </span>
            {/snippet}
          </SiteSpringSegment>
        </div>

        <!-- 右侧语言与外观偏好切换（与首页 localStorage 完全同步） -->
        <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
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
              <span
                class={[
                  'relative z-10 inline-flex',
                  active ? 'text-[var(--ink)]' : 'text-[var(--ink-muted)]',
                ]}
              >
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

          <div class="hidden xl:inline-flex">
            <SiteTactileButton href="./#download" variant="primary" size="sm" iconMotion="download">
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
            aria-controls="compare-mobile-drawer"
            aria-label={isZh ? '打开分类导航' : 'Toggle section menu'}
          >
            {#if mobileMenuOpen}
              <X size={17} aria-hidden="true" />
            {:else}
              <Menu size={17} aria-hidden="true" />
            {/if}
          </button>
        </div>
      </div>

      <!-- 顶栏底缘 2px 阅读进度条 -->
      <div
        class="pointer-events-none absolute right-0 bottom-0 left-0 h-[2px] overflow-hidden"
        aria-hidden="true"
      >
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
        id="compare-mobile-drawer"
        class="mobile-nav-drawer absolute inset-x-0 top-full z-50 border-b border-[var(--border)] bg-[var(--surface)] px-4 py-3 shadow-xl lg:hidden"
      >
        <nav class="flex flex-col gap-1">
          {#each FULL_COMPARE_CATEGORIES as cat (cat.id)}
            <a
              href={`#${cat.anchor}`}
              onclick={() => {
                lockScrollSpy(`#${cat.anchor}`);
                closeMenu();
              }}
              class={[
                'rounded-xl px-3 py-2.5 text-sm font-medium no-underline',
                activeCategory === `#${cat.anchor}`
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--ink)] hover:bg-[var(--bg-subtle)]',
              ]}
            >
              {pickText(cat.navLabel, siteState.locale)}
            </a>
          {/each}
          <a
            href="./#download"
            onclick={closeMenu}
            class="mt-1 flex items-center justify-between rounded-xl border border-[var(--border)] px-3 py-2.5 text-sm font-semibold text-[var(--accent)] no-underline"
          >
            <span>{isZh ? '立即下载' : 'Download Now'}</span>
            <ArrowDownToLine size={15} aria-hidden="true" />
          </a>
        </nav>
      </div>
    {/if}
  </header>

  <main>
    <!-- 页面标题与 5 轨道定位总览 -->
    <section class="acoustic-backdrop border-b border-[var(--border)] pt-12 pb-12 sm:pt-16 sm:pb-16">
      <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
        <div class="max-w-[780px] hero-stagger" style:--hero-delay="0ms">
          <div
            class="mb-3 inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1 text-xs font-medium text-[var(--accent)]"
          >
            <Sparkles size={13} aria-hidden="true" />
            <span>
              {isZh ? 'MOONDROP MM3A · 5 大日常场景完整对照' : 'MOONDROP MM3A · Complete Feature Matrix'}
            </span>
          </div>
          <h1 class="m-0 text-3xl font-bold tracking-tight text-[var(--ink)] sm:text-4xl">
            {isZh ? '完整功能与固件升级对照表' : 'Full Feature & Firmware Comparison'}
          </h1>
          <p class="mt-3.5 mb-0 text-base text-[var(--ink-secondary)]">
            {#if isZh}
              按日常使用场景分组对比原厂 App / 网页版、免刷机直接使用、轻量防爆音版（v2-lite）、全能旗舰版（v2-full）与进阶调试版（v2-debug）的每一项区别；软件连接后自动识别音箱当前版本。
            {:else}
              Compare the Official App / Web, Zero-Flash Studio, v2-lite, v2-full, and Advanced Debug across five everyday categories—MM3A Studio adapts automatically when your speaker connects.
            {/if}
          </p>
        </div>

        <!-- 5 条轨道定位卡片 -->
        <div
          class="mt-8 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5 hero-stagger"
          style:--hero-delay="70ms"
        >
          {#each FULL_TRACKS as track (track.id)}
            <div
              class={[
                'relative overflow-hidden rounded-[var(--r-inner)] border p-4',
                track.highlighted
                  ? 'track-card-flagship'
                  : 'border-[var(--border)] bg-[var(--surface)]',
              ]}
            >
              {#if track.highlighted}
                <span class="compare-flagship-beam" aria-hidden="true"></span>
              {/if}
              <div class="flex items-center justify-between gap-2">
                <span class="text-sm font-bold text-[var(--ink)]">
                  {pickText(track.title, siteState.locale)}
                </span>
                {#if track.badge}
                  <span
                    class="inline-flex shrink-0 items-center rounded-full bg-[var(--accent)] px-2 py-0.5 text-[10px] font-semibold text-[var(--on-accent)]"
                  >
                    {pickText(track.badge, siteState.locale)}
                  </span>
                {/if}
              </div>
              <p class="mt-1 mb-0 text-xs text-[var(--ink-secondary)]">
                {pickText(track.subtitle, siteState.locale)}
              </p>
              <div class="mt-2.5 border-t border-[var(--border-subtle)] pt-2 text-[11px] text-[var(--ink-muted)]">
                {pickText(track.flashNote, siteState.locale)}
              </div>
            </div>
          {/each}
        </div>
      </div>
    </section>

    <!-- 按 5 大模块独立卡片分组展示，留白充裕，杜绝超长文字墙 -->
    <div class="mx-auto max-w-[1200px] space-y-10 px-4 py-12 sm:space-y-12 sm:px-6 sm:py-16 lg:px-8">
      {#each CATEGORY_SECTIONS as { cat, Icon }, catIdx (cat.id)}
        <section id={cat.anchor} class="scroll-mt-20">
          <!-- 分组标题 -->
          <div
            class="mb-4 flex flex-col justify-between gap-2 sm:flex-row sm:items-end"
            {@attach scrollReveal({ delayMs: catIdx === 0 ? 0 : 20 })}
          >
            <div class="flex items-start gap-3">
              <span
                class="mt-0.5 inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--surface)] text-[var(--accent)] shadow-xs"
              >
                <Icon size={18} aria-hidden="true" />
              </span>
              <div>
                <div class="flex flex-wrap items-center gap-2">
                  <h2 class="m-0 text-xl font-bold tracking-tight text-[var(--ink)] sm:text-2xl">
                    {pickText(cat.title, siteState.locale)}
                  </h2>
                  <span
                    class="font-metrology rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--ink-muted)]"
                  >
                    {pickText(cat.dimensionTag, siteState.locale)}
                  </span>
                </div>
                <p class="mt-1 mb-0 text-sm text-[var(--ink-secondary)]">
                  {pickText(cat.subtitle, siteState.locale)}
                </p>
              </div>
            </div>
          </div>

          <!-- 桌面端圆角液态玻璃分组表格卡片（窄桌面端支持平滑横向滚动） -->
          <div
            {@attach spotlightCard}
            class="site-card site-card-spotlight hidden overflow-x-auto lg:block"
          >
            <table class="w-full min-w-[920px] table-fixed border-collapse text-left">
              <thead>
                <tr class="border-b border-[var(--border)] bg-[var(--bg-subtle)]/55">
                  <th scope="col" class="w-[22%] px-5 py-3.5 text-xs font-semibold text-[var(--ink-muted)]">
                    {isZh ? '能力项目' : 'Capability'}
                  </th>
                  {#each FULL_TRACKS as track (track.id)}
                    <th
                      scope="col"
                      class={[
                        'relative px-3.5 py-3.5 text-xs font-bold',
                        track.id === 'official'
                          ? 'w-[14%] text-[var(--ink-secondary)]'
                          : track.highlighted
                            ? 'compare-col-flagship w-[18%] text-[var(--ink)]'
                            : track.id === 'v2-debug'
                              ? 'w-[15%] text-[var(--ink)]'
                              : 'w-[15.5%] text-[var(--ink)]',
                      ]}
                    >
                      {#if track.highlighted}
                        <span class="compare-flagship-beam" aria-hidden="true"></span>
                      {/if}
                      <div class="flex items-center gap-1.5">
                        <span>{pickText(track.shortTitle, siteState.locale)}</span>
                        {#if track.badge}
                          <span
                            class="inline-flex rounded-full bg-[var(--accent)] px-1.5 py-0.25 text-[10px] font-semibold text-[var(--on-accent)]"
                          >
                            {pickText(track.badge, siteState.locale)}
                          </span>
                        {/if}
                      </div>
                    </th>
                  {/each}
                </tr>
              </thead>
              <tbody>
                {#each cat.rows as row (row.id)}
                  <tr class="compare-row border-b border-[var(--border-subtle)] last:border-b-0">
                    <th scope="row" class="px-5 py-3.5 align-top font-normal">
                      <div class="text-[13px] font-semibold text-[var(--ink)]">
                        {pickText(row.label, siteState.locale)}
                      </div>
                      {#if row.hint}
                        <div class="mt-0.5 text-[11px] leading-snug text-[var(--ink-muted)]">
                          {pickText(row.hint, siteState.locale)}
                        </div>
                      {/if}
                    </th>
                    {#each FULL_TRACKS as track (track.id)}
                      <td
                        class={[
                          'px-3.5 py-3.5 align-top text-xs leading-relaxed',
                          track.highlighted ? 'compare-col-flagship' : '',
                        ]}
                      >
                        {@render renderCell(row.cells[track.id])}
                      </td>
                    {/each}
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>

          <!-- 移动端与平板分组卡片（零横向溢出） -->
          <div class="space-y-3 lg:hidden">
            {#each cat.rows as row (row.id)}
              <article class="site-card p-4">
                <div class="border-b border-[var(--border-subtle)] pb-2.5">
                  <h3 class="m-0 text-sm font-bold text-[var(--ink)]">
                    {pickText(row.label, siteState.locale)}
                  </h3>
                  {#if row.hint}
                    <p class="mt-0.5 mb-0 text-[11px] text-[var(--ink-muted)]">
                      {pickText(row.hint, siteState.locale)}
                    </p>
                  {/if}
                </div>

                <dl class="mt-2.5 mb-0 space-y-1.5">
                  {#each FULL_TRACKS as track (track.id)}
                    <div
                      class={[
                        'flex items-start justify-between gap-3 rounded-md px-2.5 py-1.5 text-xs',
                        track.highlighted ? 'compare-mobile-flagship' : '',
                      ]}
                    >
                      <dt
                        class={[
                          'shrink-0 font-medium',
                          track.highlighted ? 'text-[var(--accent)]' : 'text-[var(--ink-muted)]',
                        ]}
                      >
                        {pickText(track.shortTitle, siteState.locale)}
                      </dt>
                      <dd class="m-0 text-right">
                        {@render renderCell(row.cells[track.id])}
                      </dd>
                    </div>
                  {/each}
                </dl>
              </article>
            {/each}
          </div>
        </section>
      {/each}

      <!-- 底部行动号召卡片 -->
      <section class="pt-2">
        <div
          {@attach spotlightCard}
          class="site-card site-card-spotlight overflow-hidden px-6 py-10 text-center sm:px-10 sm:py-12"
        >
          <div class="mx-auto max-w-[600px]">
            <h2 class="m-0 text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[1.85rem]">
              {isZh ? '准备好释放你的 MM3A 全部潜力了吗？' : 'Ready to unlock your MM3A monitors?'}
            </h2>
            <p class="mt-3 mb-0 text-sm text-[var(--ink-secondary)] sm:text-base">
              {#if isZh}
                从免刷机直接上手，到纯蓝牙无线升级解锁 18 段专业调音，全 5 端（含 Linux ARM64 / Pacman）原生安装包、稳定与预览双通道及 Homebrew 一键获取。
              {:else}
                Start zero-flash today or unlock full 18-band hardware PEQ wirelessly anytime—native installers across all 5 platforms (including Linux ARM64 & Pacman), dual stable/preview channels, and Homebrew.
              {/if}
            </p>

            <div class="mt-7 flex flex-wrap items-center justify-center gap-3">
              <SiteTactileButton
                href="./#download"
                variant="primary"
                size="lg"
                iconMotion="download"
              >
                <ArrowDownToLine size={16} aria-hidden="true" />
                <span>{isZh ? '免费下载' : 'Download Free'}</span>
              </SiteTactileButton>

              <SiteTactileButton href="./" variant="secondary" size="lg">
                <ArrowLeft size={15} aria-hidden="true" />
                <span>{isZh ? '返回首页' : 'Back to Home'}</span>
              </SiteTactileButton>

              <SiteTactileButton
                href={DOCS_FEATURE_URL}
                target="_blank"
                rel="noopener noreferrer"
                variant="outline"
                size="lg"
                iconMotion="external"
              >
                <span>{isZh ? '开源功能清单 (GitHub)' : 'Open Feature List (GitHub)'}</span>
                <ArrowUpRight size={15} aria-hidden="true" />
              </SiteTactileButton>
            </div>
          </div>
        </div>
      </section>
    </div>
  </main>

  <footer class="border-t border-[var(--border)] bg-[var(--bg)] py-10">
    <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
      <div class="flex flex-col justify-between gap-6 md:flex-row md:items-center">
        <div class="flex items-center gap-2.5">
          <BrandMark size={24} />
          <span class="text-sm font-semibold text-[var(--ink)]">MM3A Studio</span>
          <span class="font-metrology text-xs text-[var(--ink-muted)]">· MD-SP-007</span>
        </div>

        <div class="flex flex-wrap gap-x-5 gap-y-2 text-xs font-medium">
          <a href="./" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
            {isZh ? '返回首页' : 'Home'}
          </a>
          <a
            href="./#download"
            class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            {isZh ? '下载中心' : 'Downloads'}
          </a>
          <a
            href="./#faq"
            class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            {isZh ? '常见问答' : 'FAQ'}
          </a>
          <a
            href={REPO_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>GitHub</span>
            <ArrowUpRight size={12} aria-hidden="true" />
          </a>
          <a
            href={RELEASES_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '最新发行版' : 'Latest Release'}</span>
            <ArrowUpRight size={12} aria-hidden="true" />
          </a>
          <a
            href={RELEASES_ALL_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '更新日志' : 'Changelog'}</span>
            <ArrowUpRight size={12} aria-hidden="true" />
          </a>
          <a
            href={DOCS_SPEC_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '开发者技术文档' : 'Developer Specs'}</span>
            <ArrowUpRight size={12} aria-hidden="true" />
          </a>
          <a
            href={MOONDROP_HUB_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '水月雨社区' : 'MOONDROP Hub'}</span>
            <ArrowUpRight size={12} aria-hidden="true" />
          </a>
        </div>
      </div>

      <p class="mt-5 mb-0 text-xs leading-relaxed text-[var(--ink-muted)]">
        {#if isZh}
          独立开源社区项目，与水月雨（MOONDROP）官方无隶属或背书关系，所有产品名与商标归各自权利人所有。仓库与安装包不内置官方专有固件二进制；应用内支持一键匿名从官方源获取并校验 1.2.5 基线后本地合成，也保留本地离线导入。
        {:else}
          Independent open-source community project, not affiliated with or endorsed by MOONDROP. All product names and trademarks belong to their respective owners. Proprietary firmware binaries are never bundled; the app anonymously fetches and verifies the official 1.2.5 baseline locally with offline import kept as fallback.
        {/if}
      </p>
    </div>
  </footer>
</div>

<style>
  .compare-header {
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

  .track-card-flagship {
    border-color: color-mix(in srgb, var(--accent) 40%, var(--border));
    background-color: color-mix(in srgb, var(--accent) 6%, var(--surface));
    box-shadow: var(--shadow-card);
  }

  .compare-col-flagship {
    background-color: color-mix(in srgb, var(--accent) 5.5%, transparent);
    border-left: 1px solid color-mix(in srgb, var(--accent) 22%, var(--border));
    border-right: 1px solid color-mix(in srgb, var(--accent) 12%, transparent);
  }

  .compare-flagship-beam {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    height: 3px;
    background: linear-gradient(90deg, var(--accent), var(--warm));
  }

  .compare-mobile-flagship {
    background-color: color-mix(in srgb, var(--accent) 8%, transparent);
    border: 1px solid color-mix(in srgb, var(--accent) 24%, transparent);
  }

  .compare-row {
    transition: background-color 160ms var(--ease-out);
  }

  @media (hover: hover) and (pointer: fine) {
    .compare-row:hover {
      background-color: color-mix(in srgb, var(--ink) 2.2%, transparent);
    }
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
    .compare-row {
      transition-duration: 0.01ms;
    }
    .mobile-drawer-scrim,
    .mobile-nav-drawer {
      animation: none;
    }
  }
</style>
