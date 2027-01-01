<script lang="ts">
import {
  BookOpen,
  Cpu,
  Eye,
  EyeOff,
  Keyboard,
  Lightbulb,
  Radio,
  RefreshCw,
  Settings,
  Sliders,
  Sparkles,
  Terminal,
  Wifi,
  WifiOff,
  X,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import BrandMark from './components/BrandMark.svelte';
import ConsoleView from './components/ConsoleView.svelte';
import FirmwareBadge from './components/FirmwareBadge.svelte';
import GlossaryModal from './components/GlossaryModal.svelte';
import KeepAliveViewPanel from './components/ui/KeepAliveViewPanel.svelte';
import LiquidGlassSegment from './components/ui/LiquidGlassSegment.svelte';
import ToastStack from './components/ui/ToastStack.svelte';
import { FIRMWARE_TRACKS } from './lib/constants';
import { AppShellController } from './lib/controllers/app-shell-controller.svelte';
import { attachGlassPointerSpecular } from './lib/glass-pointer';
import type { MobileDeviceHubSubpage } from './lib/platform-registry';
import {
  ambientStore,
  deviceStore,
  i18nStore,
  mascotStore,
  themeStore,
  updaterStore,
} from './lib/stores';
import { glossaryStore } from './lib/stores/glossary.svelte';
import type { NavSection } from './lib/types';

const DEVICE_HUB_SUBPAGES: ReadonlyArray<{ id: MobileDeviceHubSubpage }> = [
  { id: 'light_sleep' },
  { id: 'firmware' },
];
const PREVIEW_TRACK_ITEMS = FIRMWARE_TRACKS.map((track) => ({ id: track }));

const NAV_GROUP_LISTEN = new Set<NavSection>(['console', 'eq_community', 'light_sleep']);
const NAV_GROUP_SYSTEM = new Set<NavSection>(['firmware', 'automation', 'settings']);

const shell = new AppShellController();

let m = $derived(i18nStore.m);
let listenNavItems = $derived(
  shell.visibleNavItems.filter((item) => NAV_GROUP_LISTEN.has(item.id)),
);
let systemNavItems = $derived(
  shell.visibleNavItems.filter((item) => NAV_GROUP_SYSTEM.has(item.id)),
);
let debugNavItems = $derived(shell.visibleNavItems.filter((item) => item.id === 'debug'));
let festivalInviteView = $derived.by(() => {
  const invite = ambientStore.pendingFestivalInvite;
  if (
    !invite ||
    themeStore.pureMonitorMode ||
    !shell.resolvedPlatform.supportsAmbientParticles ||
    ambientStore.activeShow !== null
  ) {
    return null;
  }
  const fest = m.easterEggs.festivals[invite.festivalId];
  return {
    label: m.easterEggs.theater.invitePillLabel(fest.name),
    title: fest.greeting,
    accentHex: invite.accentHex,
  };
});

function handleAcceptFestivalInvite(): void {
  shell.preloadDesktopExclusiveChunks();
  ambientStore.acceptFestivalInvite();
}

onMount(() => shell.mount());

$effect(() => {
  if (shell.isMobileShell && !shell.LazyMobileShell) {
    void shell.ensureMobileShellLoaded();
  }
});

$effect(() => {
  if (
    !__MM3A_MOBILE_BUILD__ &&
    !shell.isMobileShell &&
    shell.resolvedPlatform.supportsDesktopMascot &&
    !shell.LazyAcousticAssistantSlot
  ) {
    void shell.ensureAssistantSlotLoaded();
  }
});

$effect(() => {
  if (__MM3A_MOBILE_BUILD__ || shell.isMobileShell) return;
  if (
    deviceStore.activeSection === 'automation' ||
    deviceStore.activeSection === 'debug' ||
    mascotStore.customizerOpen
  ) {
    shell.preloadDesktopExclusiveChunks();
  }
});

$effect(() => {
  if (shell.mainWindowReadyDispatched) {
    shell.scheduleDesktopBackgroundPreload();
  }
});

$effect(() => {
  shell.syncDocumentDataset();
});

$effect(() => {
  shell.syncActiveSectionState(deviceStore.activeSection);
});

$effect(() => {
  shell.syncNativeIosTabBar();
});
</script>

<svelte:window onkeydown={shell.handleMainKeydown} />

{#snippet navIcon(id: NavSection)}
  {#if id === 'console'}
    <Radio class="h-4 w-4" />
  {:else if id === 'eq_community'}
    <Sliders class="h-4 w-4" />
  {:else if id === 'light_sleep'}
    <Lightbulb class="h-4 w-4" />
  {:else if id === 'firmware'}
    <Cpu class="h-4 w-4" />
  {:else if id === 'automation'}
    <Keyboard class="h-4 w-4" />
  {:else if id === 'settings'}
    <Settings class="h-4 w-4" />
  {:else}
    <Terminal class="h-4 w-4" />
  {/if}
{/snippet}

{#if shell.isMobileShell}
  {#if shell.LazyMobileShell}
    <shell.LazyMobileShell
      bind:mainEl={shell.mobileScrollEl}
      activeTab={shell.activeMobileTab}
      onTabChange={shell.handleMobileTabChange}
      title={shell.mobileHeaderTitle}
      connected={deviceStore.isOnline}
      hasError={Boolean(deviceStore.hardwareError)}
      trackLabel={shell.mobileTrackLabel}
      trackTone={shell.mobileTrackTone}
      ledHex={deviceStore.effectiveLedHex}
      locale={i18nStore.locale}
      tabs={shell.mobileTabs}
      dockLocked={shell.isOtaNavLocked}
      dockLockedNotice={m.common.notices.otaNavigationLocked}
      onStatusClick={() => (shell.mobileStatusSheetOpen = true)}
      onLockedTabAttempt={shell.handleMobileLockedTabAttempt}
    >
      <ToastStack />

      {#if shell.mountedSections.console}
        <KeepAliveViewPanel section="console" active={shell.activeMobileTab === 'console'}>
          <ConsoleView />
        </KeepAliveViewPanel>
      {/if}
      {#if shell.mountedSections.eq_community && shell.LazyEqCommunityView}
        <KeepAliveViewPanel section="eq_community" active={shell.activeMobileTab === 'eq_community'}>
          <shell.LazyEqCommunityView />
        </KeepAliveViewPanel>
      {/if}
      {#if shell.mountedSections.light_sleep || shell.mountedSections.firmware}
        <KeepAliveViewPanel section="device_hub" active={shell.activeMobileTab === 'device_hub'}>
          <div data-testid="mobile-device-hub" class="space-y-3">
            <div data-testid="mobile-device-hub-segment" class="w-full">
              <LiquidGlassSegment
                items={DEVICE_HUB_SUBPAGES}
                value={shell.mobileDeviceHubSubpage}
                layout="equal"
                role="tablist"
                ariaLabel={m.common.mobile.deviceHubAriaLabel}
                slotName="mobile-device-hub-tabs"
                accent="cyan"
                disabled={shell.isOtaNavLocked}
                class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
                trackClass="p-1"
                itemClass="flex min-h-[44px] items-center justify-center rounded-full px-3 text-xs font-semibold"
                onChange={shell.handleDeviceHubSubpageChange}
              >
                {#snippet item({ item: entry, active })}
                  <span
                    class={shell.isOtaNavLocked
                      ? 'text-studio-disabled'
                      : active
                        ? 'text-accent-cyan'
                        : 'text-studio-muted'}
                  >
                    {entry.id === 'light_sleep'
                      ? m.common.nav.light_sleep.label
                      : m.common.nav.firmware.label}
                  </span>
                {/snippet}
              </LiquidGlassSegment>
            </div>

            {#if shell.mountedSections.light_sleep && shell.LazyLightSleepView}
              <KeepAliveViewPanel
                section="light_sleep"
                active={shell.mobileDeviceHubSubpage === 'light_sleep'}
              >
                <shell.LazyLightSleepView />
              </KeepAliveViewPanel>
            {/if}
            {#if shell.mountedSections.firmware && shell.LazyFirmwareView}
              <KeepAliveViewPanel
                section="firmware"
                active={shell.mobileDeviceHubSubpage === 'firmware'}
              >
                <shell.LazyFirmwareView />
              </KeepAliveViewPanel>
            {/if}
          </div>
        </KeepAliveViewPanel>
      {/if}
      {#if shell.mountedSections.settings && shell.LazySettingsView}
        <KeepAliveViewPanel section="settings" active={shell.activeMobileTab === 'settings'}>
          <shell.LazySettingsView />
        </KeepAliveViewPanel>
      {/if}
    </shell.LazyMobileShell>
  {/if}

  <!-- 移动顶栏状态详情 Sheet：连接状态、重试连接、固件轨道与预览切换 -->
  {#if shell.LazyMobileBottomSheet}
    <shell.LazyMobileBottomSheet
      open={shell.mobileStatusSheetOpen}
      onOpenChange={(next) => (shell.mobileStatusSheetOpen = next)}
      title={deviceStore.isOnline ? deviceStore.snapshot.deviceName : m.common.firmwareBadge.offlineLabel}
      subtitle={deviceStore.isOnline
        ? shell.mobileTrackCopy.summary
        : shell.resolvedPlatform.supportsUsbHid
          ? m.common.firmwareBadge.offlineSummary
          : m.common.firmwareBadge.offlineSummaryBleOnly}
      testId="mobile-status-sheet"
    >
      <div class="space-y-3">
        <div class="grid grid-cols-2 gap-2 text-xs">
          <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3">
            <div class="text-[10.5px] text-studio-muted">{m.common.connectionSheet.firmware}</div>
            <div class="mt-1 font-mono font-semibold text-studio-ink">
              {deviceStore.isOnline
                ? deviceStore.snapshot.firmwareVersion || shell.mobileTrackCopy.shortLabel
                : m.common.connection.disconnected}
            </div>
          </div>
          <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3">
            <div class="text-[10.5px] text-studio-muted">{m.common.connectionSheet.input}</div>
            <div class="mt-1 font-semibold text-studio-ink">
              {deviceStore.isOnline
                ? m.common.inputs[deviceStore.snapshot.inputSource].label
                : m.common.connection.disconnected}
            </div>
          </div>
        </div>

        {#if deviceStore.isOnline && deviceStore.isDebugTrack && deviceStore.isPureBleConnection}
          <p
            data-testid="mobile-status-debug-usb-hint"
            class="rounded-[var(--studio-radius-inner)] border border-accent-cyan/35 bg-accent-cyan/10 px-3 py-2 text-xs leading-relaxed text-accent-cyan"
          >
            {m.common.connectionSheet.debugRequiresDesktopUsb}
          </p>
        {/if}

        {#if deviceStore.isPreviewMode}
          <div class="space-y-1.5 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3">
            <div class="text-[11px] font-semibold text-studio-muted">
              {m.common.firmwareBadge.previewGroupAriaLabel}
            </div>
            <LiquidGlassSegment
              items={PREVIEW_TRACK_ITEMS}
              value={deviceStore.snapshot.firmwareTrack}
              layout="equal"
              role="radiogroup"
              ariaLabel={m.common.firmwareBadge.previewGroupAriaLabel}
              slotName="mobile-status-preview-tracks"
              accent="cyan"
              class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
              trackClass="p-1"
              itemClass="flex min-h-[40px] items-center justify-center rounded-full px-2 text-xs font-semibold"
              onChange={(track) => {
                if (!deviceStore.hydrated) return;
                void deviceStore.switchFirmwareTrackPreview(track);
              }}
            >
              {#snippet item({ item: entry, active })}
                <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
                  {m.common.firmwareTracks[entry.id].shortLabel}
                </span>
              {/snippet}
            </LiquidGlassSegment>
          </div>
        {/if}

        <div class="flex items-center gap-2">
          <button
            type="button"
            onclick={() => void deviceStore.refreshSnapshot()}
            class="studio-btn-secondary studio-focus-ring flex min-h-[44px] flex-1 items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-ink"
          >
            <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{m.common.connectionSheet.retry}</span>
          </button>

          <button
            type="button"
            disabled={shell.isOtaNavLocked}
            onclick={() => {
              shell.mobileStatusSheetOpen = false;
              shell.handleDeviceHubSubpageChange('firmware');
            }}
            class="studio-btn-primary studio-focus-ring studio-disabled-accent flex min-h-[44px] flex-1 items-center justify-center rounded-full bg-accent-amber px-4 text-xs font-semibold text-studio-on-accent"
          >
            {m.common.connectionSheet.goToFirmware}
          </button>
        </div>

        <button
          type="button"
          data-testid="mobile-glossary-shortcut"
          onclick={() => {
            shell.mobileStatusSheetOpen = false;
            glossaryStore.openModal();
          }}
          class="studio-btn-secondary studio-focus-ring flex min-h-[44px] w-full items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-ink"
        >
          <BookOpen class="h-3.5 w-3.5 text-accent-cyan" aria-hidden="true" />
          <span>{m.settings.glossary.cardTitle}</span>
        </button>
      </div>
    </shell.LazyMobileBottomSheet>
  {/if}
{:else if !__MM3A_MOBILE_BUILD__}
  <div class="studio-window-shell flex h-screen w-screen flex-col overflow-hidden bg-studio-bg text-studio-ink">
    {#if themeStore.activeThemeId === 'vdsf-overdrive'}
      <div class="vdsf-overdrive-ribbon h-0.5 w-full shrink-0" aria-hidden="true"></div>
    {/if}

    <div class="flex min-h-0 flex-1 overflow-hidden">
      <aside
        data-testid="studio-sidebar"
        class="studio-glass-chrome studio-sidebar-shell hidden w-56 shrink-0 flex-col border-r border-studio-border bg-studio-surface md:flex"
      >
        {#if shell.isMacDesktopTauri}
          <!-- macOS Overlay 标题栏交通灯专属安全拖拽区（普通浏览器不渲染，保持 14 视图 Δ = 0 px） -->
          <div
            data-tauri-drag-region
            data-testid="macos-traffic-light-safe-bar"
            class="h-9 w-full shrink-0 select-none"
            aria-hidden="true"
          ></div>
        {/if}
        <button
          type="button"
          onclick={() => themeStore.tapBrandBadge()}
          title={m.common.brandBadgeTooltip}
          class="studio-focus-ring flex h-[52px] w-full shrink-0 items-center gap-2.5 border-b border-studio-border-soft px-3.5 text-left transition-colors hover:bg-studio-panel/60"
        >
          <BrandMark size={28} ledHex={deviceStore.effectiveLedHex} />
          <div class="flex min-w-0 items-center gap-1.5">
            <h1 class="truncate text-[13.5px] font-bold tracking-tight text-studio-ink">
              {m.common.appName}
            </h1>
            <span class="shrink-0 rounded-full bg-accent-rose/15 px-1.5 py-0.5 font-mono text-[9px] font-semibold text-accent-rose">
              VDSF
            </span>
          </div>
        </button>

        <nav
          class="flex-1 space-y-3 overflow-x-hidden overflow-y-auto px-2.5 py-3"
          aria-label={m.common.mainNavAriaLabel}
        >
          {#if listenNavItems.length > 0}
            <div class="space-y-1">
              <div class="px-2.5 text-[10px] font-semibold tracking-wider text-studio-subtle">
                {m.common.navGroups.listen}
              </div>
              <LiquidGlassSegment
                items={listenNavItems}
                value={listenNavItems.some((i) => i.id === deviceStore.activeSection)
                  ? deviceStore.activeSection
                  : null}
                orientation="vertical"
                bare
                pinned
                emitNavId
                role="navigation"
                ariaLabel={m.common.navGroups.listen}
                slotName="main-nav-listen"
                accent="amber"
                disabled={shell.isOtaNavLocked}
                trackClass="gap-0.5 [--lg-seg-thumb-radius:var(--studio-radius-inner)]"
                itemClass="flex h-[34px] w-full items-center gap-2.5 rounded-[var(--studio-radius-inner)] px-2.5 text-left"
                onChange={(next) => deviceStore.navigateSection(next)}
              >
                {#snippet item({ item: entry, active, hovered })}
                  <span
                    class={shell.isOtaNavLocked
                      ? 'text-studio-disabled'
                      : active
                        ? 'text-accent-amber'
                        : hovered
                          ? 'text-studio-ink'
                          : 'text-studio-subtle'}
                  >
                    {@render navIcon(entry.id)}
                  </span>
                  <span
                    class={`min-w-0 flex-1 truncate text-[13px] font-medium ${
                      shell.isOtaNavLocked
                        ? 'text-studio-disabled'
                        : active || hovered
                          ? 'text-studio-ink'
                          : 'text-studio-muted'
                    }`}
                  >
                    {m.common.nav[entry.id].label}
                  </span>
                {/snippet}
              </LiquidGlassSegment>
            </div>
          {/if}

          {#if systemNavItems.length > 0}
            <div class="space-y-1">
              <div class="px-2.5 text-[10px] font-semibold tracking-wider text-studio-subtle">
                {m.common.navGroups.system}
              </div>
              <LiquidGlassSegment
                items={systemNavItems}
                value={systemNavItems.some((i) => i.id === deviceStore.activeSection)
                  ? deviceStore.activeSection
                  : null}
                orientation="vertical"
                bare
                pinned
                emitNavId
                role="navigation"
                ariaLabel={m.common.navGroups.system}
                slotName="main-nav-system"
                accent="amber"
                disabled={shell.isOtaNavLocked}
                trackClass="gap-0.5 [--lg-seg-thumb-radius:var(--studio-radius-inner)]"
                itemClass="flex h-[34px] w-full items-center gap-2.5 rounded-[var(--studio-radius-inner)] px-2.5 text-left"
                onChange={(next) => deviceStore.navigateSection(next)}
              >
                {#snippet item({ item: entry, active, hovered })}
                  <span
                    class={shell.isOtaNavLocked
                      ? 'text-studio-disabled'
                      : active
                        ? 'text-accent-amber'
                        : hovered
                          ? 'text-studio-ink'
                          : 'text-studio-subtle'}
                  >
                    {@render navIcon(entry.id)}
                  </span>
                  <span
                    class={`min-w-0 flex-1 truncate text-[13px] font-medium ${
                      shell.isOtaNavLocked
                        ? 'text-studio-disabled'
                        : active || hovered
                          ? 'text-studio-ink'
                          : 'text-studio-muted'
                    }`}
                  >
                    {m.common.nav[entry.id].label}
                  </span>
                  {#if entry.id === 'settings' && updaterStore.hasVisibleUpdate && !themeStore.pureMonitorMode}
                    <span
                      data-testid="settings-nav-update-dot"
                      aria-label={m.settings.appUpdate.navUpdateDotAriaLabel}
                      class="h-2 w-2 shrink-0 rounded-full bg-accent-amber"
                    ></span>
                  {/if}
                {/snippet}
              </LiquidGlassSegment>
            </div>
          {/if}

          {#if debugNavItems.length > 0}
            <div class="border-t border-studio-border-soft pt-2.5">
              <LiquidGlassSegment
                items={debugNavItems}
                value={deviceStore.activeSection === 'debug' ? 'debug' : null}
                orientation="vertical"
                bare
                emitNavId
                role="navigation"
                ariaLabel={m.common.nav.debug.label}
                slotName="main-nav-debug"
                accent="amber"
                disabled={shell.isOtaNavLocked}
                trackClass="gap-0.5 [--lg-seg-thumb-radius:var(--studio-radius-inner)]"
                itemClass="flex h-[34px] w-full items-center gap-2.5 rounded-[var(--studio-radius-inner)] px-2.5 text-left"
                onChange={(next) => deviceStore.navigateSection(next)}
              >
                {#snippet item({ item: entry, active, hovered })}
                  <span
                    class={shell.isOtaNavLocked
                      ? 'text-studio-disabled'
                      : active
                        ? 'text-accent-amber'
                        : hovered
                          ? 'text-studio-ink'
                          : 'text-studio-subtle'}
                  >
                    {@render navIcon(entry.id)}
                  </span>
                  <span
                    class={`min-w-0 flex-1 truncate text-[13px] font-medium ${
                      shell.isOtaNavLocked
                        ? 'text-studio-disabled'
                        : active || hovered
                          ? 'text-studio-ink'
                          : 'text-studio-muted'
                    }`}
                  >
                    {m.common.nav[entry.id].label}
                  </span>
                {/snippet}
              </LiquidGlassSegment>
            </div>
          {/if}
        </nav>

        <div class="relative shrink-0 space-y-2 border-t border-studio-border p-2.5">
          {#if festivalInviteView}
            <div
              data-testid="festival-invite-pill"
              role="region"
              aria-label={festivalInviteView.label}
              class="studio-surface-glass studio-glass-floating pointer-events-auto absolute right-2.5 bottom-full left-2.5 z-40 mb-2 flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface/94 py-1 pr-1 pl-2.5 shadow-lg backdrop-blur-xl"
              style={`border-color:${festivalInviteView.accentHex}55;`}
            >
              <button
                type="button"
                data-testid="festival-invite-accept"
                title={festivalInviteView.title}
                onclick={handleAcceptFestivalInvite}
                class="studio-focus-ring flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 rounded-full py-0.5 text-left text-[11px] font-medium text-studio-ink transition-colors hover:text-accent-cyan"
              >
                <Sparkles
                  class="h-3.5 w-3.5 shrink-0"
                  style={`color:${festivalInviteView.accentHex};`}
                />
                <span class="truncate">{festivalInviteView.label}</span>
              </button>
              <button
                type="button"
                data-testid="festival-invite-dismiss"
                aria-label={m.easterEggs.theater.inviteDismissAria}
                onclick={() => ambientStore.dismissFestivalInvite()}
                class="studio-focus-ring flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-studio-muted transition-colors hover:bg-studio-elevated hover:text-studio-ink"
              >
                <X class="h-3 w-3" />
              </button>
            </div>
          {/if}

          {#if shell.resolvedPlatform.supportsDesktopMascot}
            <div
              data-testid="studio-assistant-slot-shell"
              class="shrink-0"
              style={`height:${shell.assistantSlotHeightPx}px;`}
            >
              {#if shell.LazyAcousticAssistantSlot}
                <shell.LazyAcousticAssistantSlot />
              {:else}
                <div
                  aria-hidden="true"
                  class="h-full w-full rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border)] bg-studio-bg/85"
                ></div>
              {/if}
            </div>
          {/if}

          <div
            data-testid="studio-device-status"
            class="flex h-8 items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 px-2.5 text-[11px]"
          >
            <span
              class={`inline-flex min-w-0 items-center gap-1.5 font-mono font-medium tabular-nums ${shell.connectionStatus.textClass}`}
            >
              <span class={`h-1.5 w-1.5 shrink-0 rounded-full ${shell.connectionStatus.dotClass}`}></span>
              <span class="truncate">{shell.connectionStatus.label}</span>
            </span>
            {#if deviceStore.snapshot.connected}
              <Wifi class="h-3 w-3 shrink-0 text-studio-subtle" aria-hidden="true" />
            {:else}
              <WifiOff class="h-3 w-3 shrink-0 text-studio-subtle" aria-hidden="true" />
            {/if}
          </div>
        </div>
      </aside>

      <div class="flex min-w-0 flex-1 flex-col overflow-hidden">
        <header
          {@attach attachGlassPointerSpecular}
          data-testid="studio-header"
          data-tauri-drag-region={shell.isMacDesktopTauri ? '' : undefined}
          class={`studio-surface-glass studio-glass-chrome flex shrink-0 items-center border-b border-studio-border bg-studio-surface/90 px-4 backdrop-blur-md xl:px-6 ${
            shell.isCompactDesktopNav
              ? 'safe-top studio-macos-header-offset min-h-[52px] pb-2.5'
              : 'h-[52px]'
          }`}
        >
          <div
            data-tauri-drag-region={shell.isMacDesktopTauri ? '' : undefined}
            class="flex w-full flex-row items-center justify-between gap-3 xl:gap-4"
          >
            <div
              data-tauri-drag-region={shell.isMacDesktopTauri ? '' : undefined}
              class="flex min-w-0 flex-1 items-center gap-2.5"
            >
              <button
                type="button"
                data-tauri-drag-region="false"
                onclick={() => themeStore.tapBrandBadge()}
                class="shrink-0 md:hidden"
                aria-label={m.common.brandBadgeAriaLabel}
              >
                <BrandMark size={26} ledHex={deviceStore.effectiveLedHex} />
              </button>
              <h2
                data-tauri-drag-region={shell.isMacDesktopTauri ? '' : undefined}
                class="truncate text-[15px] font-bold tracking-tight text-studio-ink"
              >
                {shell.currentNav.label}
              </h2>
            </div>

            <div
              data-tauri-drag-region="false"
              class="flex min-w-0 shrink-0 items-center gap-2"
            >
              <button
                type="button"
                onclick={() => themeStore.togglePureMonitorMode()}
                title={themeStore.pureMonitorMode
                  ? m.common.pureMonitor.expandTooltip
                  : m.common.pureMonitor.enableTooltip}
                class="inline-flex min-h-8 items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1 text-xs font-medium text-studio-muted transition-colors hover:text-studio-ink md:hidden"
              >
                {#if themeStore.pureMonitorMode}
                  <Eye class="h-3.5 w-3.5" />
                  <span>{m.common.pureMonitor.expandShort}</span>
                {:else}
                  <EyeOff class="h-3.5 w-3.5" />
                  <span>{m.common.pureMonitor.enableShort}</span>
                {/if}
              </button>

              <button
                type="button"
                data-testid="header-glossary-shortcut"
                onclick={() => glossaryStore.openModal()}
                title={m.settings.glossary.shortcutTooltip}
                aria-label={m.settings.glossary.shortcutTooltip}
                class="studio-btn-glass studio-focus-ring inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 text-xs font-medium text-studio-muted transition-colors hover:border-accent-cyan/45 hover:text-studio-ink"
              >
                <BookOpen class="h-3.5 w-3.5 text-accent-cyan" aria-hidden="true" />
                <span class="hidden sm:inline">{m.settings.glossary.shortcutLabel}</span>
              </button>

              <FirmwareBadge />
            </div>
          </div>
        </header>

        <ToastStack />

        <main
          bind:this={shell.mainScrollEl}
          data-testid="studio-main"
          class="safe-main-bottom studio-main-canvas studio-scroll-stable flex-1 overflow-x-hidden overflow-y-auto px-4 py-4 xl:px-6 xl:py-5"
        >
          {#if shell.mountedSections.console}
            <KeepAliveViewPanel section="console" active={deviceStore.activeSection === 'console'}>
              <ConsoleView />
            </KeepAliveViewPanel>
          {/if}
          {#if shell.mountedSections.eq_community && shell.LazyEqCommunityView}
            <KeepAliveViewPanel
              section="eq_community"
              active={deviceStore.activeSection === 'eq_community'}
            >
              <shell.LazyEqCommunityView />
            </KeepAliveViewPanel>
          {/if}
          {#if shell.mountedSections.light_sleep && shell.LazyLightSleepView}
            <KeepAliveViewPanel
              section="light_sleep"
              active={deviceStore.activeSection === 'light_sleep'}
            >
              <shell.LazyLightSleepView />
            </KeepAliveViewPanel>
          {/if}
          {#if shell.mountedSections.firmware && shell.LazyFirmwareView}
            <KeepAliveViewPanel
              section="firmware"
              active={deviceStore.activeSection === 'firmware'}
            >
              <shell.LazyFirmwareView />
            </KeepAliveViewPanel>
          {/if}
          {#if shell.mountedSections.automation && shell.LazyAutomationView}
            <KeepAliveViewPanel
              section="automation"
              active={deviceStore.activeSection === 'automation'}
            >
              <shell.LazyAutomationView />
            </KeepAliveViewPanel>
          {/if}
          {#if shell.mountedSections.settings && shell.LazySettingsView}
            <KeepAliveViewPanel
              section="settings"
              active={deviceStore.activeSection === 'settings'}
            >
              <shell.LazySettingsView />
            </KeepAliveViewPanel>
          {/if}
          {#if shell.mountedSections.debug && shell.LazyDebugView}
            <KeepAliveViewPanel section="debug" active={deviceStore.activeSection === 'debug'}>
              <shell.LazyDebugView />
            </KeepAliveViewPanel>
          {/if}
        </main>

        {#if shell.isCompactDesktopNav}
          <nav
            class="safe-bottom studio-surface-glass studio-glass-chrome fixed right-0 bottom-0 left-0 z-30 border-t border-studio-border bg-studio-surface/95 px-1 pt-1.5 backdrop-blur-md md:hidden"
            aria-label={m.common.mobileNavAriaLabel}
          >
            <LiquidGlassSegment
              items={shell.visibleNavItems}
              value={deviceStore.activeSection}
              orientation="horizontal"
              bare
              role="navigation"
              ariaLabel={m.common.mobileNavAriaLabel}
              slotName="mobile-nav-rail"
              accent="amber"
              disabled={shell.isOtaNavLocked}
              trackClass="w-full gap-0.5 [--lg-seg-thumb-radius:var(--studio-radius-control)]"
              itemClass="flex min-h-11 min-w-11 flex-col items-center justify-center gap-0.5 rounded-[var(--studio-radius-control)] py-1 text-center text-[10px] font-medium"
              onChange={(next) => deviceStore.navigateSection(next)}
            >
              {#snippet item({ item: entry, active })}
                <span class={shell.isOtaNavLocked ? 'text-studio-disabled' : active ? 'text-accent-amber' : 'text-studio-muted'}>
                  {@render navIcon(entry.id)}
                </span>
                <span class={shell.isOtaNavLocked ? 'text-studio-disabled' : active ? 'text-accent-amber' : 'text-studio-muted'}>
                  {m.common.nav[entry.id].mobileLabel}
                </span>
              {/snippet}
            </LiquidGlassSegment>
          </nav>
        {/if}
      </div>
    </div>

    {#if shell.resolvedPlatform.supportsAmbientParticles && shell.LazyAmbientEffectsCanvas}
      <shell.LazyAmbientEffectsCanvas vuLevel={shell.ambientVuLevel} />
    {/if}
    {#if shell.resolvedPlatform.supportsDesktopMascot && shell.LazyMascotCustomizerModal}
      <shell.LazyMascotCustomizerModal />
    {/if}
  </div>
{/if}

<GlossaryModal />
