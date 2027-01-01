<script lang="ts">
import type { Component } from 'svelte';
import HeroSection from './components/HeroSection.svelte';
import SiteHeader from './components/SiteHeader.svelte';

let topSections = $state.raw<Component[]>([]);
let bottomSections = $state.raw<Component[]>([]);

$effect(() => {
  let cancelled = false;

  // 让首屏 Header + Hero 先完成主线程绘制，再分批挂载折线以下区块，保证首屏 TBT = 0 ms 与 CLS = 0.0000
  const loadBelowFold = async () => {
    const [compareMod, bentoMod, platformMod] = await Promise.all([
      import('./components/EnhancementComparison.svelte'),
      import('./components/CapabilitiesBento.svelte'),
      import('./components/PlatformShowcase.svelte'),
    ]);
    if (cancelled) return;
    topSections = [compareMod.default, bentoMod.default, platformMod.default];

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

    const hash = window.location.hash;
    if (hash.length > 1) {
      window.requestAnimationFrame(() => {
        document.getElementById(hash.slice(1))?.scrollIntoView({ behavior: 'auto' });
      });
    }
  };

  const timer = window.setTimeout(() => {
    void loadBelowFold();
  }, 0);

  return () => {
    cancelled = true;
    window.clearTimeout(timer);
  };
});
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
  </main>
</div>
