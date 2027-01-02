<script lang="ts">
import { ArrowDownToLine, ArrowLeft, Menu, Monitor, Moon, Sun, X } from '@lucide/svelte';
import { FULL_COMPARE_CATEGORIES } from '../lib/compare-data';
import { createScrollSpy } from '../lib/scroll-spy.svelte';
import { pickText } from '../lib/site-data';
import { type AppearanceMode, type SiteLocale, siteState } from '../lib/site-state.svelte';
import BrandMark from './BrandMark.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

let isZh = $derived(siteState.locale === 'zh-CN');
let mobileMenuOpen = $state(false);
let headerEl = $state<HTMLElement | null>(null);
let scrollProgressEl = $state<HTMLElement | null>(null);

const scrollSpy = createScrollSpy({
  sectionIds: FULL_COMPARE_CATEGORIES.map((cat) => cat.anchor),
  initialActive: `#${FULL_COMPARE_CATEGORIES[0].anchor}`,
  fallbackFirst: true,
  rescanWhenIncomplete: false,
  probeRatio: 0.32,
  probeMaxOffset: 240,
});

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

$effect(() => scrollSpy.attach(headerEl, scrollProgressEl));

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
          value={scrollSpy.active}
          onchange={(href) => scrollSpy.lock(href)}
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
              scrollSpy.lock(`#${cat.anchor}`);
              closeMenu();
            }}
            class={[
              'rounded-xl px-3 py-2.5 text-sm font-medium no-underline',
              scrollSpy.active === `#${cat.anchor}`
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
