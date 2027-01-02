<script lang="ts">
import type { Snippet } from 'svelte';
import type { MobileTabId } from '../../lib/platform-registry';
import {
  DEFAULT_NATIVE_IOS_TABBAR_CLEARANCE_OFFSET_PX,
  nativeIosTabBarStore,
} from '../../lib/stores/native-ios-tabbar.svelte';
import type { StudioLocale } from '../../lib/types';
import MobileDockScrubHint from '../onboarding/MobileDockScrubHint.svelte';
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
  nativeTabBarActive?: boolean;
  onStatusClick?: () => void;
  onLockedTabAttempt?: () => void;
  header?: Snippet;
  subbar?: Snippet;
  dock?: Snippet;
  mainEl?: HTMLElement | null;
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
  nativeTabBarActive,
  onStatusClick,
  onLockedTabAttempt,
  header,
  subbar,
  dock,
  mainEl = $bindable<HTMLElement | null>(null),
  children,
}: Props = $props();

let hasSubbar = $derived(Boolean(subbar));
let isNativeTabBarActive = $derived(nativeTabBarActive ?? nativeIosTabBarStore.active);
let nativeTabBarClearance = $derived(
  isNativeTabBarActive
    ? `${Math.round(nativeIosTabBarStore.heightPt + DEFAULT_NATIVE_IOS_TABBAR_CLEARANCE_OFFSET_PX)}px`
    : undefined,
);
</script>

<div
  data-testid="mobile-shell"
  data-has-subbar={hasSubbar ? '1' : '0'}
  data-dock-locked={dockLocked ? '1' : '0'}
  data-native-ios-tabbar={isNativeTabBarActive ? '1' : '0'}
  style:--mobile-subbar-h={hasSubbar ? '4.25rem' : '0px'}
  style:--native-ios-tabbar-clearance={nativeTabBarClearance}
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
    bind:this={mainEl}
    data-testid="mobile-shell-main"
    class="mobile-shell-main min-h-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-y-contain"
  >
    <div class="mobile-shell-content mx-auto w-full max-w-[960px] pt-3">
      {@render children()}
    </div>
  </main>

  <!-- 底部渐进式滚动边缘柔化蒙版：羽化滚入底栏后方的内容文字，消除视觉顶撞 -->
  <div
    aria-hidden="true"
    data-testid="mobile-scroll-edge-bottom"
    class="mobile-scroll-edge-bottom pointer-events-none fixed inset-x-0 bottom-0 z-30"
  >
    <div class="mobile-scroll-edge-bottom-blur"></div>
    <div class="mobile-scroll-edge-bottom-scrim"></div>
  </div>

  {#if subbar}
    <div
      data-testid="mobile-shell-subbar"
      class="mobile-shell-subbar-anchor pointer-events-none fixed inset-x-0 z-[35] flex justify-center px-3.5"
    >
      <div class="pointer-events-auto w-full max-w-[540px]">
        {@render subbar()}
      </div>
    </div>
  {/if}

  {#if !dock}
    <MobileDockScrubHint {nativeTabBarActive} {dockLocked} />
  {/if}

  {#if dock}
    {@render dock()}
  {:else if !isNativeTabBarActive}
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
    padding-left: max(0.75rem, env(safe-area-inset-left, 0px));
    padding-right: max(0.75rem, env(safe-area-inset-right, 0px));
  }

  /* 底部安全清空间隙置于内容包裹层而非滚动容器本体，避免 position:sticky 吸底条与容器 padding-bottom 双重叠加漂移 */
  .mobile-shell-content {
    padding-bottom: calc(
      7.25rem + var(--mobile-subbar-h, 0px) +
        max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px))
    );
  }

  :global(:root[data-os='android']) .mobile-shell-content {
    padding-bottom: calc(
      7.75rem + var(--mobile-subbar-h, 0px) +
        max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px))
    );
  }

  [data-dock-locked='1'] .mobile-shell-content {
    padding-bottom: calc(
      9.75rem + var(--mobile-subbar-h, 0px) +
        max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px))
    );
  }

  :global(:root[data-os='android']) [data-dock-locked='1'] .mobile-shell-content {
    padding-bottom: calc(
      10.25rem + var(--mobile-subbar-h, 0px) +
        max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px))
    );
  }

  .mobile-scroll-edge-bottom {
    height: calc(
      6.25rem + var(--mobile-subbar-h, 0px) +
        max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px))
    );
  }

  .mobile-scroll-edge-bottom-blur {
    position: absolute;
    inset: 0;
    -webkit-backdrop-filter: blur(14px) saturate(140%);
    backdrop-filter: blur(14px) saturate(140%);
    -webkit-mask-image: linear-gradient(
      to top,
      #000 0%,
      #000 42%,
      rgba(0, 0, 0, 0.45) 72%,
      transparent 100%
    );
    mask-image: linear-gradient(
      to top,
      #000 0%,
      #000 42%,
      rgba(0, 0, 0, 0.45) 72%,
      transparent 100%
    );
  }

  .mobile-scroll-edge-bottom-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to top,
      var(--color-studio-bg) 0%,
      color-mix(in oklab, var(--color-studio-bg) 88%, transparent) 36%,
      color-mix(in oklab, var(--color-studio-bg) 42%, transparent) 70%,
      transparent 100%
    );
  }

  :global(:root[data-glass='off']) .mobile-scroll-edge-bottom-blur,
  :global(:root[data-os='linux']) .mobile-scroll-edge-bottom-blur,
  :global(:root[data-os='android']) .mobile-scroll-edge-bottom-blur {
    display: none;
  }

  @media (prefers-reduced-transparency: reduce) {
    .mobile-scroll-edge-bottom-blur {
      display: none;
    }
  }

  .mobile-shell-subbar-anchor {
    bottom: calc(5.75rem + max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px)));
  }

  :global(:root[data-os='android']) .mobile-shell-subbar-anchor {
    bottom: calc(6.25rem + max(env(safe-area-inset-bottom, 0px), var(--android-safe-bottom, 0px)));
  }

  /* 原生 iOS 液态玻璃底栏激活时，释放底部实色遮罩让内容卡片真实滚入原生药丸后方产生 120Hz 折射 */
  [data-native-ios-tabbar='1'] .mobile-shell-content {
    padding-bottom: calc(
      var(--native-ios-tabbar-clearance, 5.75rem) + var(--mobile-subbar-h, 0px) +
        env(safe-area-inset-bottom)
    );
  }

  [data-native-ios-tabbar='1'] .mobile-scroll-edge-bottom {
    height: calc(3.25rem + env(safe-area-inset-bottom));
  }

  [data-native-ios-tabbar='1'] .mobile-scroll-edge-bottom-blur {
    opacity: 0;
  }

  [data-native-ios-tabbar='1'] .mobile-scroll-edge-bottom-scrim {
    background: linear-gradient(
      to top,
      color-mix(in oklab, var(--color-studio-bg) 16%, transparent) 0%,
      transparent 100%
    );
  }

  [data-native-ios-tabbar='1'] .mobile-shell-subbar-anchor {
    bottom: calc(var(--native-ios-tabbar-clearance, 5.75rem) + env(safe-area-inset-bottom));
  }

  @container studio-mobile-main (min-width: 640px) {
    .mobile-shell-content {
      padding-left: 0.75rem;
      padding-right: 0.75rem;
    }
  }
</style>
