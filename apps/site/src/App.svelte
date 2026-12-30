<script lang="ts">
import CapabilitiesBento from './components/CapabilitiesBento.svelte';
import DownloadHub from './components/DownloadHub.svelte';
import FaqAndFooter from './components/FaqAndFooter.svelte';
import FirmwareComparator from './components/FirmwareComparator.svelte';
import HeroSection from './components/HeroSection.svelte';
import PlatformShowcase from './components/PlatformShowcase.svelte';
import SiteHeader from './components/SiteHeader.svelte';
</script>

<div class="min-h-screen bg-[var(--bg)] text-[var(--ink)]">
  <SiteHeader />
  <main>
    <HeroSection />
    <CapabilitiesBento />
    <PlatformShowcase />
    <FirmwareComparator />
    <DownloadHub />
    <FaqAndFooter />
  </main>
</div>
