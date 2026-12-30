<script lang="ts">
import { Globe, Menu, Monitor, Moon, Sun, X } from '@lucide/svelte';
import { NAV_LINKS, pickText, REPO_URL } from '../lib/site-data';
import { type AppearanceMode, siteState } from '../lib/site-state.svelte';
import BrandMark from './BrandMark.svelte';

let mobileMenuOpen = $state(false);

const appearanceOptions: ReadonlyArray<{
  mode: AppearanceMode;
  labelZh: string;
  labelEn: string;
}> = [
  { mode: 'light', labelZh: '浅色', labelEn: 'Light' },
  { mode: 'system', labelZh: '跟随系统', labelEn: 'System' },
  { mode: 'dark', labelZh: '深色', labelEn: 'Dark' },
];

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

<header class="site-header sticky top-0 z-50 border-b border-[var(--border)]">
  <div class="mx-auto flex h-16 max-w-[1200px] items-center justify-between gap-4 px-4 sm:px-6 lg:px-8">
    <a
      href="#top"
      class="pressable flex shrink-0 items-center gap-2.5 rounded-lg py-1 text-[var(--ink)] no-underline"
      aria-label="MM3A Studio Home"
    >
      <BrandMark size={30} />
      <span class="text-[0.95rem] font-semibold tracking-tight">MM3A Studio</span>
    </a>

    <nav
      aria-label={siteState.locale === 'zh-CN' ? '主导航' : 'Primary navigation'}
      class="hidden items-center gap-1 lg:flex"
    >
      {#each NAV_LINKS as item (item.href)}
        <a
          href={item.href}
          class="nav-link rounded-full px-3.5 py-1.5 text-sm font-medium text-[var(--ink-secondary)] no-underline"
        >
          {pickText(item.label, siteState.locale)}
        </a>
      {/each}
    </nav>

    <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
      <button
        type="button"
        onclick={() => siteState.toggleLocale()}
        class="pressable inline-flex h-9 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 text-xs font-medium text-[var(--ink)] sm:px-3"
        aria-label={siteState.locale === 'zh-CN' ? 'Switch to English' : '切换为简体中文'}
      >
        <Globe size={14} aria-hidden="true" class="shrink-0 text-[var(--ink-muted)]" />
        <span>{siteState.locale === 'zh-CN' ? 'EN' : '中文'}</span>
      </button>

      <div
        role="group"
        aria-label={siteState.locale === 'zh-CN' ? '外观模式' : 'Appearance mode'}
        class="inline-flex h-9 items-center rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] p-0.5"
      >
        {#each appearanceOptions as opt (opt.mode)}
          <button
            type="button"
            onclick={() => siteState.setAppearance(opt.mode)}
            aria-pressed={siteState.appearance === opt.mode}
            aria-label={siteState.locale === 'zh-CN' ? opt.labelZh : opt.labelEn}
            title={siteState.locale === 'zh-CN' ? opt.labelZh : opt.labelEn}
            class={[
              'pressable inline-flex h-7 w-7 items-center justify-center rounded-full',
              siteState.appearance === opt.mode
                ? 'bg-[var(--surface)] text-[var(--ink)] shadow-xs'
                : 'text-[var(--ink-muted)]',
            ]}
          >
            {#if opt.mode === 'light'}
              <Sun size={14} aria-hidden="true" />
            {:else if opt.mode === 'system'}
              <Monitor size={14} aria-hidden="true" />
            {:else}
              <Moon size={14} aria-hidden="true" />
            {/if}
          </button>
        {/each}
      </div>

      <a
        href={REPO_URL}
        target="_blank"
        rel="noopener noreferrer"
        class="pressable hidden h-9 items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3.5 text-xs font-medium text-[var(--ink)] no-underline sm:inline-flex"
        aria-label="GitHub Repository"
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
          <path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.11.79-.25.79-.56 0-.28-.01-1.02-.02-2-3.2.7-3.88-1.54-3.88-1.54-.52-1.33-1.28-1.68-1.28-1.68-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.76 2.7 1.25 3.36.96.1-.75.4-1.25.73-1.54-2.55-.29-5.24-1.28-5.24-5.68 0-1.25.45-2.28 1.19-3.08-.12-.29-.52-1.46.11-3.04 0 0 .97-.31 3.18 1.18a11.08 11.08 0 0 1 5.78 0c2.21-1.49 3.18-1.18 3.18-1.18.63 1.58.23 2.75.11 3.04.74.8 1.19 1.83 1.19 3.08 0 4.41-2.7 5.39-5.27 5.67.42.36.79 1.06.79 2.14 0 1.55-.01 2.79-.01 3.17 0 .31.21.67.8.56A11.51 11.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z" />
        </svg>
        <span>GitHub</span>
      </a>

      <button
        type="button"
        onclick={() => (mobileMenuOpen = !mobileMenuOpen)}
        class="pressable inline-flex h-9 w-9 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--surface)] text-[var(--ink)] lg:hidden"
        aria-expanded={mobileMenuOpen}
        aria-controls="mobile-nav-drawer"
        aria-label={siteState.locale === 'zh-CN' ? '打开导航菜单' : 'Toggle navigation menu'}
      >
        {#if mobileMenuOpen}
          <X size={17} aria-hidden="true" />
        {:else}
          <Menu size={17} aria-hidden="true" />
        {/if}
      </button>
    </div>
  </div>

  {#if mobileMenuOpen}
    <div
      id="mobile-nav-drawer"
      class="border-t border-[var(--border)] bg-[var(--surface)] px-4 py-3 lg:hidden"
    >
      <nav class="flex flex-col gap-1">
        {#each NAV_LINKS as item (item.href)}
          <a
            href={item.href}
            onclick={closeMenu}
            class="rounded-xl px-3 py-2.5 text-sm font-medium text-[var(--ink)] no-underline hover:bg-[var(--bg-subtle)]"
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
    backdrop-filter: blur(18px) saturate(160%);
    -webkit-backdrop-filter: blur(18px) saturate(160%);
  }

  .nav-link {
    transition:
      color 150ms ease,
      background-color 150ms ease;
  }

  @media (hover: hover) and (pointer: fine) {
    .nav-link:hover {
      color: var(--ink);
      background-color: var(--bg-subtle);
    }
  }
</style>
