<script lang="ts">
import type { Snippet } from 'svelte';
import type { MobileTabId } from '../../lib/platform-registry';
import type { StudioLocale } from '../../lib/types';
import MobileBottomDock, { type MobileBottomDockTab } from './MobileBottomDock.svelte';
import MobileHeader, { type MobileTrackTone } from './MobileHeader.svelte';

interface Props {
  activeTab: MobileTabId;
  onTabChange: (next: MobileTabId) => void;
  title: string;
  connected: boolean;
  hasError?: boolean;
  trackLabel: string;
  trackTone?: MobileTrackTone;
  ledHex?: string;
  locale?: StudioLocale;
  tabs?: readonly MobileBottomDockTab[];
  dockLocked?: boolean;
  dockLockedNotice?: string;
  onStatusClick?: () => void;
  onLockedTabAttempt?: () => void;
  header?: Snippet;
  subbar?: Snippet;
  dock?: Snippet;
  children: Snippet;
}

let {
  activeTab,
  onTabChange,
  title,
  connected,
  hasError = false,
  trackLabel,
  trackTone,
  ledHex,
  locale,
  tabs,
  dockLocked = false,
  dockLockedNotice,
  onStatusClick,
  onLockedTabAttempt,
  header,
  subbar,
  dock,
  children,
}: Props = $props();

let hasSubbar = $derived(Boolean(subbar));
</script>

<div
  data-testid="mobile-shell"
  data-has-subbar={hasSubbar ? '1' : '0'}
  class="studio-main-canvas relative flex h-[100dvh] w-full flex-col overflow-hidden text-studio-ink"
>
  {#if header}
    {@render header()}
  {:else}
    <MobileHeader
      {title}
      {connected}
      {hasError}
      {trackLabel}
      {trackTone}
      {ledHex}
      {locale}
      {onStatusClick}
    />
  {/if}

  <main
    data-testid="mobile-shell-main"
    class="mobile-shell-main min-h-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-y-contain"
    style:--mobile-subbar-h={hasSubbar ? '4.25rem' : '0px'}
  >
    <div class="mobile-shell-content mx-auto w-full max-w-[960px] pt-3">
      {@render children()}
    </div>
  </main>

  {#if subbar}
    <div
      data-testid="mobile-shell-subbar"
      class="mobile-shell-subbar-anchor pointer-events-none fixed inset-x-0 z-30 flex justify-center px-3.5"
    >
      <div class="pointer-events-auto w-full max-w-[540px]">
        {@render subbar()}
      </div>
    </div>
  {/if}

  {#if dock}
    {@render dock()}
  {:else}
    <MobileBottomDock
      {activeTab}
      onChange={onTabChange}
      {tabs}
      locked={dockLocked}
      lockedNotice={dockLockedNotice}
      {locale}
      onLockedAttempt={onLockedTabAttempt}
    />
  {/if}
</div>

<style>
  .mobile-shell-main {
    container-type: inline-size;
    container-name: studio-mobile-main;
    padding-left: max(0.75rem, env(safe-area-inset-left));
    padding-right: max(0.75rem, env(safe-area-inset-right));
    padding-bottom: calc(5.75rem + var(--mobile-subbar-h, 0px) + env(safe-area-inset-bottom));
  }

  .mobile-shell-subbar-anchor {
    bottom: calc(4.75rem + env(safe-area-inset-bottom));
  }

  @container studio-mobile-main (min-width: 640px) {
    .mobile-shell-content {
      padding-left: 0.75rem;
      padding-right: 0.75rem;
    }
  }
</style>
