<script lang="ts">
import { Info, X } from '@lucide/svelte';
import { resolveActiveGuideForView } from '../../lib/onboarding/registry';
import { deviceStore, i18nStore, onboardingStore, otaStore } from '../../lib/stores';

let guidesCopy = $derived(i18nStore.m.onboarding.guides);
let isOtaLocked = $derived(otaStore.isOtaLocked || deviceStore.isOtaLocked);

let activeGuide = $derived(
  resolveActiveGuideForView(
    'tray',
    {
      hydrated: onboardingStore.hydrated && deviceStore.hydrated,
      isMobile: false,
      isAndroid: false,
      isNativeIosTabBar: false,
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
    role="note"
    data-testid="tray-first-use-hint"
    class="flex items-start justify-between gap-2 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-panel/85 px-2.5 py-2 text-[10.5px] leading-snug text-studio-muted"
  >
    <div class="flex min-w-0 items-start gap-1.5">
      <Info class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
      <p class="min-w-0 flex-1 break-words">{guidesCopy.trayFirstUse.body}</p>
    </div>
    <button
      type="button"
      data-testid="tray-first-use-hint-dismiss"
      aria-label={guidesCopy.dismissAriaLabel}
      onclick={() => void onboardingStore.markTrayHintDismissed()}
      class="studio-focus-ring -mr-0.5 -mt-0.5 flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-studio-subtle transition-colors hover:bg-studio-elevated hover:text-studio-ink"
    >
      <X class="h-3 w-3" aria-hidden="true" />
    </button>
  </div>
{/if}
