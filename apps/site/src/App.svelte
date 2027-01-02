<script lang="ts">
import type { Component } from 'svelte';
import HeroSection from './components/HeroSection.svelte';
import SiteHeader from './components/SiteHeader.svelte';
import { RELEASES_ALL_URL } from './lib/site-data';
import { siteState } from './lib/site-state.svelte';

let topSections = $state.raw<Component[]>([]);
let bottomSections = $state.raw<Component[]>([]);
let loadFailed = $state(false);
let loadAttempt = $state(0);

let isZh = $derived(siteState.locale === 'zh-CN');

$effect(() => {
  const _attempt = loadAttempt;
  void _attempt;
  let cancelled = false;
  let userScrolled = false;
  const initialHash = window.location.hash;
  const initialTargetId = initialHash.length > 1 ? initialHash.slice(1) : null;
  let hashPending = initialTargetId !== null && document.getElementById(initialTargetId) === null;

  const markUserScroll = () => {
    userScrolled = true;
  };

  const tryScrollToInitialHash = () => {
    if (!hashPending || !initialTargetId || userScrolled || window.scrollY >= 10) {
      return;
    }
    const target = document.getElementById(initialTargetId);
    if (!target) {
      return;
    }
    hashPending = false;
    window.requestAnimationFrame(() => {
      if (!cancelled && !userScrolled && window.scrollY < 10) {
        target.scrollIntoView({ behavior: 'auto' });
      }
    });
  };

  window.addEventListener('wheel', markUserScroll, { passive: true, once: true });
  window.addEventListener('touchmove', markUserScroll, { passive: true, once: true });

  // 让首屏 Header + Hero 先完成主线程绘制，再分批挂载折线以下区块，保证首屏 TBT = 0 ms 与 CLS = 0.0000
  const loadBelowFold = async () => {
    loadFailed = false;
    try {
      const [compareMod, platformMod, bentoMod] = await Promise.all([
        import('./components/EnhancementComparison.svelte'),
        import('./components/PlatformShowcase.svelte'),
        import('./components/CapabilitiesBento.svelte'),
      ]);
      if (cancelled) return;
      topSections = [compareMod.default, platformMod.default, bentoMod.default];
      window.requestAnimationFrame(tryScrollToInitialHash);

      await new Promise<void>((resolve) => {
        window.setTimeout(resolve, 0);
      });
      if (cancelled) return;

      const [firmwareMod, downloadMod, faqMod] = await Promise.all([
        import('./components/FirmwareComparator.svelte'),
        import('./components/DownloadHub.svelte'),
        import('./components/FaqAndFooter.svelte'),
      ]);
      if (cancelled) return;
      bottomSections = [firmwareMod.default, downloadMod.default, faqMod.default];
      window.requestAnimationFrame(tryScrollToInitialHash);
    } catch {
      if (!cancelled) {
        loadFailed = true;
      }
    }
  };

  const timer = window.setTimeout(() => {
    void loadBelowFold();
  }, 0);

  return () => {
    cancelled = true;
    window.clearTimeout(timer);
    window.removeEventListener('wheel', markUserScroll);
    window.removeEventListener('touchmove', markUserScroll);
  };
});

function retryBelowFold() {
  loadAttempt += 1;
}
</script>

<div class="min-h-screen bg-[var(--bg)] text-[var(--ink)]">
  <SiteHeader />
  <main>
    <HeroSection />
    {#each topSections as Section, idx (idx)}
      <Section />
    {/each}
    {#each bottomSections as Section, idx (idx)}
      <Section />
    {/each}
    {#if loadFailed}
      <section class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-16">
        <div class="mx-auto max-w-[680px] px-4 text-center sm:px-6">
          <div class="site-card p-7">
            <p class="m-0 text-base font-semibold text-[var(--ink)]">
              {isZh ? '页面模块加载失败' : 'Failed to load page sections'}
            </p>
            <p class="mt-2 mb-0 text-sm text-[var(--ink-secondary)]">
              {isZh
                ? '可能因网络连接中断或站点刚发布新版本导致资源失效，可重新加载或直接前往 GitHub Releases 获取安装包。'
                : 'A network interruption or fresh site update may have interrupted loading. Retry below or open GitHub Releases directly.'}
            </p>
            <div class="mt-5 flex flex-wrap items-center justify-center gap-3">
              <button
                type="button"
                onclick={retryBelowFold}
                class="pressable rounded-full bg-[var(--accent)] px-5 py-2 text-sm font-semibold text-[var(--on-accent)]"
              >
                {isZh ? '重试加载' : 'Retry'}
              </button>
              <button
                type="button"
                onclick={() => window.location.reload()}
                class="pressable rounded-full border border-[var(--border-strong)] bg-[var(--surface)] px-5 py-2 text-sm font-medium text-[var(--ink)]"
              >
                {isZh ? '刷新页面' : 'Reload Page'}
              </button>
              <a
                href={RELEASES_ALL_URL}
                target="_blank"
                rel="noopener noreferrer"
                class="rounded-full border border-[var(--border)] px-5 py-2 text-sm font-medium text-[var(--accent)] no-underline hover:underline"
              >
                {isZh ? '前往 GitHub Releases' : 'Open GitHub Releases'}
              </a>
            </div>
          </div>
        </div>
      </section>
    {/if}
  </main>
</div>
