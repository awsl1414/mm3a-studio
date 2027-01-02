<script lang="ts">
import { Sparkles, X } from '@lucide/svelte';
import { resolveActiveGuideForView } from '../../lib/onboarding/registry';
import { deviceStore, i18nStore, onboardingStore, otaStore } from '../../lib/stores';
import { nativeIosTabBarStore } from '../../lib/stores/native-ios-tabbar.svelte';

interface Props {
  nativeTabBarActive?: boolean;
  dockLocked?: boolean;
}

let { nativeTabBarActive, dockLocked = false }: Props = $props();

let guidesCopy = $derived(i18nStore.m.onboarding.guides);
let isOtaLocked = $derived(dockLocked || otaStore.isOtaLocked || deviceStore.isOtaLocked);
let isNativeIosTabBar = $derived(nativeTabBarActive ?? nativeIosTabBarStore.active);
let isAndroid = $derived(deviceStore.extendedPlatform.os === 'android');

let activeGuide = $derived(
  resolveActiveGuideForView(
    'mobile_dock',
    {
      hydrated: onboardingStore.hydrated && deviceStore.hydrated,
      isMobile: deviceStore.extendedPlatform.formFactor === 'mobile',
      isAndroid,
      isNativeIosTabBar,
      connected: deviceStore.isOnline,
      connectionPhase: deviceStore.connectionPhase,
      firmwareTrack: deviceStore.snapshot.firmwareTrack,
      linuxUsbDenied: false,
      isOtaLocked,
      hasFirmwareUpdateBanner: false,
      hasFirmwareUpdateAvailable: false,
    },
    onboardingStore.dismissedGuideSet,
  ),
);
</script>

{#if activeGuide}
  <div
    data-testid="mobile-dock-scrub-hint"
    role="note"
    class="mobile-dock-scrub-hint-anchor pointer-events-none fixed inset-x-0 z-[36] flex justify-center px-4"
  >
    <div
      class="studio-surface-glass studio-glass-floating pointer-events-auto inline-flex max-w-[380px] items-center gap-2 rounded-full border border-accent-cyan/35 bg-studio-panel/92 py-1.5 pr-1.5 pl-3 text-[11px] font-medium text-studio-ink shadow-md backdrop-blur-lg"
    >
      <Sparkles class="h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
      <span class="min-w-0 truncate">
        {isAndroid ? guidesCopy.mobileDockScrub.textAndroid : guidesCopy.mobileDockScrub.textDefault}
      </span>
      <button
        type="button"
        data-testid="mobile-dock-scrub-hint-dismiss"
        aria-label={guidesCopy.dismissAriaLabel}
        onclick={() => void onboardingStore.dismissGuide('mobile-dock-scrub-hint')}
        class="studio-focus-ring flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink"
      >
        <X class="h-3 w-3" aria-hidden="true" />
      </button>
    </div>
  </div>
{/if}

<style>
  .mobile-dock-scrub-hint-anchor {
    bottom: calc(
      5.5rem + max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px))
    );
  }

  :global(:root[data-os='android']) .mobile-dock-scrub-hint-anchor {
    bottom: calc(
      6rem + max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px))
    );
  }
</style>
