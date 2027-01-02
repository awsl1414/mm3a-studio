<script lang="ts">
import { BookOpen, Compass, Info, RefreshCw, Sliders } from '@lucide/svelte';
import { FIRMWARE_TRACKS } from '../../lib/constants';
import { deviceStore, i18nStore, onboardingStore } from '../../lib/stores';
import LiquidGlassSegment from '../ui/LiquidGlassSegment.svelte';
import MobileBottomSheet from '../ui/MobileBottomSheet.svelte';

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  trackLabel: string;
  trackSummary: string;
  isOtaNavLocked: boolean;
  onNavigateFirmware: () => void;
  onNavigateEq: () => void;
  onOpenGlossary: () => void;
  onOpenOnboarding?: () => void;
}

const PREVIEW_TRACK_ITEMS = FIRMWARE_TRACKS.map((track) => ({ id: track }));

let {
  open,
  onOpenChange,
  trackLabel,
  trackSummary,
  isOtaNavLocked,
  onNavigateFirmware,
  onNavigateEq,
  onOpenGlossary,
  onOpenOnboarding,
}: Props = $props();

let m = $derived(i18nStore.m);
let resolvedPlatform = $derived(deviceStore.extendedPlatform);
// Android 原生 BLE / USB OTG 传输驱动尚未接线，在非预览离线态如实展示进度说明，
// 避免引导用户反复点击无效的「重试连接」。
let isAndroidTransportPending = $derived(
  resolvedPlatform.os === 'android' && !deviceStore.isOnline && !deviceStore.isPreviewMode,
);

let sheetTitle = $derived(
  deviceStore.isOnline ? deviceStore.snapshot.deviceName : m.common.firmwareBadge.offlineLabel,
);

let sheetSubtitle = $derived.by(() => {
  if (deviceStore.isOnline) return trackSummary;
  if (isAndroidTransportPending) return m.common.firmwareBadge.offlineSummaryAndroidPending;
  return resolvedPlatform.supportsUsbHid
    ? m.common.firmwareBadge.offlineSummary
    : m.common.firmwareBadge.offlineSummaryBleOnly;
});
</script>

<MobileBottomSheet
  {open}
  {onOpenChange}
  title={sheetTitle}
  subtitle={sheetSubtitle}
  testId="mobile-status-sheet"
>
  <div class="space-y-3">
    <div class="grid grid-cols-2 gap-2 text-xs">
      <div class="rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3">
        <div class="text-[10.5px] text-studio-muted">{m.common.connectionSheet.firmware}</div>
        <div class="mt-1 font-mono font-semibold text-studio-ink">
          {deviceStore.isOnline
            ? deviceStore.snapshot.firmwareVersion || trackLabel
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

    {#if isAndroidTransportPending}
      <div
        data-testid="mobile-status-android-pending"
        class="flex items-start gap-2.5 rounded-[var(--studio-radius-inner)] border border-accent-cyan/30 bg-accent-cyan/10 p-3 text-xs leading-relaxed"
      >
        <Info class="mt-0.5 h-4 w-4 shrink-0 text-accent-cyan" aria-hidden="true" />
        <div class="min-w-0 space-y-1">
          <div class="font-semibold text-studio-ink">
            {m.common.connectionSheet.androidTransportPendingTitle}
          </div>
          <p class="text-studio-muted">
            {m.common.connectionSheet.androidTransportPendingBody}
          </p>
        </div>
      </div>
    {/if}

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
          disabled={isOtaNavLocked}
          class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
          trackClass="p-1"
          itemClass="flex min-h-[40px] items-center justify-center rounded-full px-2 text-xs font-semibold"
          onChange={(track) => {
            if (isOtaNavLocked || !deviceStore.hydrated) return;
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
      {#if isAndroidTransportPending}
        <button
          type="button"
          data-testid="mobile-status-open-eq"
          disabled={isOtaNavLocked}
          onclick={() => {
            onOpenChange(false);
            onNavigateEq();
          }}
          class="studio-btn-secondary studio-focus-ring flex min-h-[44px] flex-1 items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-ink"
        >
          <Sliders class="h-3.5 w-3.5 text-accent-cyan" aria-hidden="true" />
          <span>{m.common.connectionSheet.openEqWorkbench}</span>
        </button>
      {:else}
        <button
          type="button"
          data-testid="mobile-status-retry"
          disabled={isOtaNavLocked}
          onclick={() => {
            if (isOtaNavLocked) return;
            void deviceStore.refreshSnapshot();
          }}
          class="studio-btn-secondary studio-focus-ring studio-disabled-surface flex min-h-[44px] flex-1 items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-ink"
        >
          <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" aria-hidden="true" />
          <span>{m.common.connectionSheet.retry}</span>
        </button>
      {/if}

      <button
        type="button"
        disabled={isOtaNavLocked}
        onclick={() => {
          onOpenChange(false);
          onNavigateFirmware();
        }}
        class="studio-btn-primary studio-focus-ring studio-disabled-accent flex min-h-[44px] flex-1 items-center justify-center rounded-full bg-accent-amber px-4 text-xs font-semibold text-studio-on-accent"
      >
        {m.common.connectionSheet.goToFirmware}
      </button>
    </div>

    <div class="grid grid-cols-2 gap-2">
      <button
        type="button"
        data-testid="mobile-onboarding-shortcut"
        onclick={() => {
          onOpenChange(false);
          if (onOpenOnboarding) {
            onOpenOnboarding();
          } else {
            onboardingStore.openChecklist();
          }
        }}
        class="studio-btn-secondary studio-focus-ring flex min-h-[44px] w-full items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 text-xs font-medium text-studio-ink"
      >
        <Compass class="h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
        <span class="truncate">{m.onboarding.hub.mobileShortcutLabel}</span>
      </button>

      <button
        type="button"
        data-testid="mobile-glossary-shortcut"
        onclick={() => {
          onOpenChange(false);
          onOpenGlossary();
        }}
        class="studio-btn-secondary studio-focus-ring flex min-h-[44px] w-full items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 text-xs font-medium text-studio-ink"
      >
        <BookOpen class="h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
        <span class="truncate">{m.settings.glossary.shortcutLabel}</span>
      </button>
    </div>
  </div>
</MobileBottomSheet>
