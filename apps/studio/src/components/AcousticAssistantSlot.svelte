<script lang="ts">
import {
  ArrowDownLeft,
  ArrowUpRight,
  Eye,
  EyeOff,
  Music,
  Sliders,
  SlidersHorizontal,
  Sparkles,
  Volume2,
  VolumeX,
  X,
} from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { INPUT_SOURCE_MAP, MASCOT_SLOT_HEIGHTS } from '../lib/constants';
import { AssistantSlotController } from '../lib/controllers/assistant-slot-controller.svelte';
import {
  formatDepartureNote,
  formatDepartureTag,
  formatReturnLandedNote,
} from '../lib/mascot-reactions';
import {
  aiStore,
  ambientStore,
  deviceStore,
  mascotStore,
  otaStore,
  themeStore,
} from '../lib/stores';
import type { MascotExpression, MascotSize } from '../lib/types';
import { useViewActive, useViewI18n } from '../lib/view-active-context';
import MascotCharacter from './mascot/MascotCharacter.svelte';

interface Props {
  bubblePlacement?: 'top' | 'bottom';
}

let { bubblePlacement = 'top' }: Props = $props();

const PORTRAIT_SIZE_CLASS: Record<MascotSize, string> = {
  compact: 'h-[56px] w-[56px]',
  balanced: 'h-[72px] w-[72px]',
  showcase: 'h-[88px] w-[88px]',
};

const EXPRESSION_CHIP_CLASS: Record<MascotExpression, string> = {
  calm: 'border-accent-cyan/35 bg-accent-cyan/12 text-accent-cyan',
  listening: 'border-accent-emerald/40 bg-accent-emerald/14 text-accent-emerald',
  muted: 'border-accent-rose/45 bg-accent-rose/14 text-accent-rose',
  tuning: 'border-accent-cyan/45 bg-accent-cyan/15 text-accent-cyan',
  monitoring: 'border-accent-emerald/40 bg-accent-emerald/12 text-accent-emerald',
  guarding_flash: 'border-accent-amber/45 bg-accent-amber/14 text-accent-amber',
  ota_escort: 'border-accent-cyan/45 bg-accent-cyan/14 text-accent-cyan',
  night_owl: 'border-accent-amber/40 bg-accent-amber/12 text-accent-amber',
  secret_overdrive: 'border-accent-rose/50 bg-accent-rose/15 text-accent-rose',
  happy_tap: 'border-accent-rose/45 bg-accent-rose/15 text-accent-rose',
};

const isViewActive = useViewActive();
const viewI18n = useViewI18n();
let viewActive = $derived(isViewActive());
let slotRoot: HTMLDivElement | null = null;
let mainEqCanvas = $state<HTMLCanvasElement | null>(null);
let outEqCanvas = $state<HTMLCanvasElement | null>(null);

const ctrl = new AssistantSlotController({
  deviceStore,
  mascotStore,
  themeStore,
  ambientStore,
  otaStore,
  aiStore,
  getLocale: () => viewI18n.locale,
  getViewActive: isViewActive,
});

let m = $derived(viewI18n.m);
let mascotCopy = $derived(m.easterEggs.mascot);
let storyCopy = $derived(m.mascot);
let personaCopy = $derived(mascotCopy.personas[mascotStore.persona]);
let displayName = $derived(mascotStore.name.trim() || personaCopy.name);
let headerDisplayName = $derived(
  mascotStore.name.trim() === '' && personaCopy.name.length > 8
    ? personaCopy.shortName
    : displayName,
);
let activeLedHex = $derived(INPUT_SOURCE_MAP[deviceStore.snapshot.inputSource].ledColorHex);
let isCompactSlot = $derived(mascotStore.size === 'compact');
let expressionCopy = $derived(mascotCopy.expressions[ctrl.expression]);
let isSpeakerMuted = $derived(deviceStore.isOnline && deviceStore.snapshot.muted);
let canClickUnmute = $derived(isSpeakerMuted && deviceStore.canControlMasterVolume);

/** 严格维持 108 / 132 / 152 / 62 px 固定像素高度，保障 14 视图 Δ = 0 px。 */
let slotHeightPx = $derived(
  themeStore.pureMonitorMode
    ? MASCOT_SLOT_HEIGHTS.collapsed
    : MASCOT_SLOT_HEIGHTS[mascotStore.size],
);

let portraitClass = $derived(PORTRAIT_SIZE_CLASS[mascotStore.size]);
let avatarErrorMessage = $derived(
  mascotStore.avatarErrorCode ? m.easterEggs.avatarErrors[mascotStore.avatarErrorCode] : null,
);

let displayLine = $derived.by(() => {
  if (avatarErrorMessage) return avatarErrorMessage;
  if (ctrl.steppingOut) return storyCopy.slot.departingHint;
  if (!deviceStore.isOnline && ctrl.expression === 'calm') {
    return m.easterEggs.assistantSlot.offlineStandbyLine;
  }
  if (
    mascotStore.customGreeting &&
    (ctrl.expression === 'calm' || ctrl.expression === 'happy_tap')
  ) {
    return mascotStore.customGreeting;
  }
  if (
    !themeStore.pureMonitorMode &&
    (ctrl.expression === 'calm' ||
      ctrl.expression === 'happy_tap' ||
      ctrl.expression === 'listening')
  ) {
    if (ambientStore.effect === 'festive-seasonal' && ambientStore.activeFestival) {
      return m.easterEggs.festivals[ambientStore.activeFestival].miaLine;
    }
    if (ambientStore.effect !== 'off' && ambientStore.effect !== 'festive-seasonal') {
      return m.easterEggs.ambientMiaLines[ambientStore.effect];
    }
    if (ambientStore.activeFestival && ctrl.expression === 'calm') {
      return m.easterEggs.festivals[ambientStore.activeFestival].miaLine;
    }
  }
  return expressionCopy.line;
});

let departureTagText = $derived(formatDepartureTag(mascotStore.departureReason, m));

let deskNoteText = $derived.by(() => {
  if (ctrl.expression === 'ota_escort') return mascotCopy.slot.desktopStatusOta;
  if (mascotStore.desktopDockedPopover) {
    return mascotStore.desktopDockEdge === 'top_peek'
      ? mascotCopy.slot.desktopStatusDockTop
      : mascotCopy.slot.desktopStatusDockSide;
  }
  return formatDepartureNote(mascotStore.departureReason, m);
});

let landedNoticeText = $derived(
  mascotStore.landedNoticeReason ? formatReturnLandedNote(mascotStore.landedNoticeReason, m) : null,
);

let bubblePool = $derived([
  ...(mascotStore.customGreeting ? [mascotStore.customGreeting] : []),
  ...mascotCopy.tapLines,
  ...m.easterEggs.secretQuotes,
]);

let bubbleText = $derived(
  ctrl.aiBubbleOverride ??
    bubblePool[mascotStore.bubbleQuoteIndex % Math.max(1, bubblePool.length)] ??
    expressionCopy.line,
);

$effect(() => {
  void [
    deviceStore.vuTelemetry,
    deviceStore.snapshot.connected,
    deviceStore.snapshot.muted,
    deviceStore.snapshot.masterVolume,
    mascotStore.audioReactive,
    themeStore.pureMonitorMode,
    deviceStore.isPreviewMode,
    viewActive,
  ];
  untrack(() => ctrl.syncVuFromSnapshot());
});

$effect(() => {
  void [themeStore.pureMonitorMode, mascotStore.interactiveBubble, ctrl.isOutOnDesktop, viewActive];
  untrack(() => ctrl.syncBubbleAvailability());
});

$effect(() => {
  void [ctrl.isOutOnDesktop, mascotStore.transitionPhase];
  untrack(() => ctrl.syncLandingTransition());
});

$effect(() => {
  void [themeStore.activeThemeId, themeStore.customThemes, themeStore.resolvedScheme];
  untrack(() => ctrl.refreshEqPalette());
});

$effect(() => {
  void [
    ctrl.eqBarHeights,
    ctrl.liveVuLevel,
    deviceStore.snapshot.muted,
    mascotStore.audioReactive,
    themeStore.pureMonitorMode,
    viewActive,
  ];
  const mainEl = mainEqCanvas;
  const outEl = outEqCanvas;
  untrack(() => {
    ctrl.attachEqCanvases(mainEl, outEl);
    ctrl.scheduleMiniEqPaint();
  });
});

onMount(() => {
  ctrl.attachSlotRoot(slotRoot);
  ctrl.attachEqCanvases(mainEqCanvas, outEqCanvas);
  return ctrl.mount();
});
</script>

<!-- 严格固定像素高度与相对定位锚点：悬停提示、回家气泡与互动弹窗全部脱离文档流，保证 14 视图 Δ = 0 px -->
<div
  bind:this={slotRoot}
  data-testid="studio-assistant-slot"
  class="relative shrink-0"
  style={`height:${slotHeightPx}px;`}
>
  <!-- 悬停立绘时柔和浮现的「走出桌面」玻璃提示气泡（脱离文档流，零布局扰动） -->
  {#if ctrl.portraitHovered && ctrl.canUseDesktopPet && !ctrl.isOutOnDesktop && !themeStore.pureMonitorMode && !ctrl.bubbleOpen && !landedNoticeText}
    <div
      role="status"
      class="studio-surface-glass pointer-events-none absolute right-2 bottom-full left-2 z-40 mb-1.5 flex items-center justify-center gap-1.5 rounded-full border border-accent-cyan/40 bg-studio-surface/92 px-3 py-1 text-[11px] font-medium text-studio-ink shadow-lg backdrop-blur-md"
    >
      <Sparkles class="h-3 w-3 shrink-0 text-accent-cyan" />
      <span class="truncate">
        {mascotStore.patrolInviteVisible
          ? storyCopy.slot.patrolInviteTooltip
          : mascotCopy.slot.stepOutHoverHint}
      </span>
    </div>
  {/if}

  <!-- 归位着陆后短暂弹出的温馨回家台词气泡（脱离文档流，3.2 秒自动收起） -->
  {#if landedNoticeText && !ctrl.isOutOnDesktop && !themeStore.pureMonitorMode && !ctrl.bubbleOpen}
    <div
      role="status"
      data-testid="mascot-landed-home-bubble"
      class="studio-surface-glass pointer-events-none absolute right-1 bottom-full left-1 z-40 mb-1.5 flex items-start gap-1.5 rounded-[var(--studio-radius-card)] border border-accent-cyan/45 bg-studio-surface/94 px-2.5 py-1.5 text-[10.5px] leading-snug text-studio-ink shadow-lg backdrop-blur-md"
    >
      <Sparkles class="mt-0.5 h-3 w-3 shrink-0 text-accent-cyan" />
      <span class="line-clamp-2">{landedNoticeText}</span>
    </div>
  {/if}

  {#if ctrl.bubbleOpen && mascotStore.interactiveBubble && !themeStore.pureMonitorMode && !ctrl.isOutOnDesktop}
    <div
      role="dialog"
      aria-label={displayName}
      class={`studio-surface-glass absolute right-0 left-0 z-40 rounded-[var(--studio-radius-card)] border border-accent-rose/45 bg-studio-surface/95 p-3 text-studio-ink shadow-xl backdrop-blur-md ${
        bubblePlacement === 'bottom' ? 'top-full mt-2' : 'bottom-full mb-2'
      }`}
    >
      <div class="flex items-center justify-between gap-2">
        <span class="inline-flex min-w-0 items-center gap-1 text-[11px] font-semibold text-studio-ink">
          <Sparkles class="h-3 w-3 shrink-0 text-accent-rose" />
          <span class="truncate">{displayName}</span>
        </span>
        <button
          type="button"
          onclick={() => (ctrl.bubbleOpen = false)}
          aria-label={mascotCopy.bubble.closeAriaLabel}
          class="shrink-0 rounded-full p-0.5 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
        >
          <X class="h-3 w-3" />
        </button>
      </div>

      <p class="mt-1.5 text-[11px] leading-relaxed text-studio-muted">
        {bubbleText}
      </p>

      <div class="mt-2.5 flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          disabled={!deviceStore.canControlMasterVolume}
          title={deviceStore.canControlMasterVolume
            ? undefined
            : mascotCopy.bubble.muteUnavailableTooltip}
          onclick={() => void deviceStore.toggleMute()}
          class="studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1 text-[10px] font-medium text-studio-ink transition-colors hover:bg-studio-panel"
        >
          {#if deviceStore.snapshot.muted}
            <Volume2 class="h-3 w-3 text-accent-emerald" />
            <span>{mascotCopy.bubble.unmuteAction}</span>
          {:else}
            <VolumeX class="h-3 w-3 text-accent-rose" />
            <span>{mascotCopy.bubble.muteAction}</span>
          {/if}
        </button>

        <button
          type="button"
          disabled={deviceStore.isOtaLocked} onclick={() => ctrl.switchQuickSection()}
          class="studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1 text-[10px] font-medium text-studio-ink transition-colors hover:bg-studio-panel"
        >
          <Sliders class="h-3 w-3 text-accent-cyan" />
          <span>
            {deviceStore.activeSection === 'eq_community'
              ? mascotCopy.bubble.goToConsoleAction
              : mascotCopy.bubble.goToEqAction}
          </span>
        </button>

        <button
          type="button"
          onclick={() => ctrl.handleNextNote(bubblePool.length)}
          class="inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1 text-[10px] font-medium text-studio-muted transition-colors hover:bg-studio-panel hover:text-studio-ink"
        >
          <Sparkles class="h-3 w-3 text-accent-amber" />
          <span>{mascotCopy.bubble.nextNoteAction}</span>
        </button>
      </div>
    </div>
  {/if}

  <div
    class={[
      'flex h-full w-full flex-col justify-between overflow-hidden rounded-[var(--studio-radius-inner)] border bg-studio-bg/85 transition-[border-color,box-shadow] duration-200',
      isCompactSlot ? 'px-2.5 py-2' : 'p-2.5',
      ctrl.nearHomeSlot
        ? [
            'border-accent-cyan/80',
            viewActive && !ctrl.reducedMotion && 'slot-near-home-glow',
          ]
        : 'border-[var(--studio-card-border)]',
    ]}
  >
    <div class="flex h-5 shrink-0 items-center justify-between gap-1">
      <div class="flex min-w-0 items-center gap-1">
        <span
          data-testid="mascot-header-name"
          class={`text-[11px] font-semibold text-studio-ink ${
            isSpeakerMuted ? 'shrink-0 whitespace-nowrap' : 'truncate'
          }`}
          title={displayName}
        >
          {headerDisplayName}
        </span>
        {#if isSpeakerMuted}
          {#if canClickUnmute}
            <button
              type="button"
              data-testid="mascot-speaker-unmute-chip"
              onclick={() => void deviceStore.toggleMute()}
              title={mascotCopy.slot.unmuteSpeakerTooltip}
              aria-label={mascotCopy.slot.unmuteSpeakerTooltip}
              class={`studio-focus-ring inline-flex shrink-0 cursor-pointer items-center gap-0.5 rounded-full border px-1.5 py-0.5 font-mono text-[9px] leading-none font-semibold transition-colors hover:bg-accent-rose/24 ${EXPRESSION_CHIP_CLASS.muted}`}
            >
              <VolumeX class="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
              <span>{mascotCopy.expressions.muted.chip}</span>
            </button>
          {:else}
            <span
              data-testid="mascot-speaker-muted-chip"
              title={mascotCopy.slot.speakerMutedReadonlyTooltip}
              class={`inline-flex shrink-0 items-center gap-0.5 rounded-full border px-1.5 py-0.5 font-mono text-[9px] leading-none font-semibold ${EXPRESSION_CHIP_CLASS.muted}`}
            >
              <VolumeX class="h-2.5 w-2.5 shrink-0" aria-hidden="true" />
              <span>{mascotCopy.expressions.muted.chip}</span>
            </span>
          {/if}
        {:else}
          <span
            data-testid="mascot-expression-chip"
            class={`shrink-0 rounded-full border px-1.5 py-0.5 font-mono text-[9px] leading-none font-semibold ${EXPRESSION_CHIP_CLASS[ctrl.expression]}`}
          >
            {expressionCopy.chip}
          </span>
        {/if}
      </div>

      <div class="flex shrink-0 items-center gap-0.5">
        {#if ctrl.canUseDesktopPet && !themeStore.pureMonitorMode && !ctrl.isOutOnDesktop}
          <button
            type="button"
            data-testid="mascot-step-out-btn"
            onclick={() => ctrl.stepOutToDesktop()}
            title={mascotCopy.slot.stepOutButtonTooltip}
            aria-label={mascotCopy.slot.stepOutButtonTooltip}
            class="rounded-full p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-accent-cyan"
          >
            <ArrowUpRight class="h-3 w-3" />
          </button>
        {/if}

        <button
          type="button"
          onclick={() => mascotStore.openCustomizer()}
          title={mascotCopy.slot.customizeTooltip}
          aria-label={mascotCopy.slot.customizeTooltip}
          class="rounded-full p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
        >
          <SlidersHorizontal class="h-3 w-3" />
        </button>

        <button
          type="button"
          onclick={() => ctrl.togglePureMonitorMode()}
          title={themeStore.pureMonitorMode
            ? m.easterEggs.assistantSlot.expandTooltip
            : m.easterEggs.assistantSlot.collapseTooltip}
          aria-label={themeStore.pureMonitorMode
            ? m.easterEggs.assistantSlot.expandTooltip
            : m.easterEggs.assistantSlot.collapseTooltip}
          class="rounded-full p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
        >
          {#if themeStore.pureMonitorMode}
            <Eye class="h-3 w-3" />
          {:else}
            <EyeOff class="h-3 w-3" />
          {/if}
        </button>
      </div>
    </div>

    {#if !themeStore.pureMonitorMode}
      {#if ctrl.isOutOnDesktop}
        <!-- 离位留守小便签（严格等高零跳变，支持拖拽近槽青金磁吸接收态） -->
        <div
          data-testid="mascot-desktop-active-card"
          class={[
            'flex min-h-0 flex-1 flex-col justify-between overflow-hidden rounded-[var(--studio-radius-control)] border px-2 transition-[border-color,background-color] duration-200',
            isCompactSlot ? 'mt-1 py-1' : 'mt-1.5 py-1.5',
            ctrl.nearHomeSlot
              ? 'border-accent-cyan/75 bg-accent-cyan/12'
              : 'border-accent-amber/30 bg-studio-panel/60',
          ]}
        >
          {#if ctrl.nearHomeSlot}
            <div class="flex min-h-0 flex-1 items-center gap-2">
              <div class="relative flex h-7 w-7 shrink-0 items-center justify-center">
                <svg
                  viewBox="0 0 36 36"
                  class={[
                    'h-7 w-7 overflow-visible',
                    viewActive && !ctrl.reducedMotion && ctrl.nearHomeSlot && 'slot-portal-spin',
                  ]}
                  aria-hidden="true"
                >
                  <circle
                    cx="18"
                    cy="18"
                    r="14"
                    fill="none"
                    stroke="var(--color-accent-cyan)"
                    stroke-width="1.6"
                    stroke-dasharray="5 3"
                  />
                  <circle
                    cx="18"
                    cy="18"
                    r="9"
                    fill="none"
                    stroke="var(--color-accent-amber)"
                    stroke-width="1.2"
                    opacity="0.85"
                  />
                </svg>
                <Sparkles class="absolute h-3.5 w-3.5 text-accent-cyan" />
              </div>
              <div class="min-w-0 flex-1">
                <p class="truncate text-[11px] font-semibold text-accent-cyan">
                  {storyCopy.slot.nearHomeSlotHint}
                </p>
                <p class="mt-0.5 truncate text-[10px] text-studio-muted">
                  {storyCopy.slot.nearHomeSlotSubHint}
                </p>
              </div>
            </div>
          {:else}
            <div class="flex min-h-0 items-start gap-1.5">
              <span
                class="flex h-4 w-4 shrink-0 items-center justify-center rounded-full border border-accent-amber/40 bg-accent-amber/14 text-accent-amber"
                aria-hidden="true"
              >
                <Music class="h-2.5 w-2.5" />
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1">
                  <p class="truncate text-[10.5px] leading-[14px] font-semibold text-studio-ink">
                    {storyCopy.slot.noteTitle(displayName)}
                  </p>
                  <span
                    class="shrink-0 rounded-full border border-accent-cyan/35 bg-accent-cyan/10 px-1.5 py-0.5 text-[8.5px] leading-none font-medium text-accent-cyan"
                  >
                    {departureTagText}
                  </span>
                </div>
                <p class="mt-0.5 truncate text-[10px] leading-[13px] text-studio-muted">
                  {deskNoteText}
                </p>
              </div>
            </div>

            <div class="mt-1 flex shrink-0 items-center justify-between gap-1.5">
              <div class="flex items-center gap-1.5">
                <span class="relative flex h-2 w-2 shrink-0" aria-hidden="true">
                  {#if viewActive && !ctrl.reducedMotion && !deviceStore.snapshot.muted && ctrl.liveVuLevel > 0.05}
                    <span
                      class="absolute inline-flex h-full w-full animate-ping rounded-full bg-accent-cyan opacity-60"
                    ></span>
                  {/if}
                  <span
                    class={`relative inline-flex h-2 w-2 rounded-full ${
                      deviceStore.snapshot.muted ? 'bg-studio-muted/45' : 'bg-accent-cyan'
                    }`}
                  ></span>
                </span>
                <div class="slot-eq-bars flex h-2 items-end" aria-hidden="true">
                  <canvas
                    bind:this={outEqCanvas}
                    data-testid="slot-eq-canvas-out"
                    aria-hidden="true"
                    class="slot-eq-canvas block h-2 w-[30px]"
                  ></canvas>
                </div>
              </div>

              <button
                type="button"
                data-testid="mascot-recall-btn"
                onclick={() => ctrl.recallFromDesktop()}
                title={mascotCopy.slot.recallButtonTooltip}
                aria-label={mascotCopy.slot.recallButtonTooltip}
                class="inline-flex shrink-0 items-center gap-1 rounded-full border border-accent-cyan/45 bg-accent-cyan/12 px-2 py-0.5 text-[10px] leading-[13px] font-semibold text-accent-cyan transition-colors hover:bg-accent-cyan/22"
              >
                <ArrowDownLeft class="h-3 w-3" />
                <span>{storyCopy.slot.whistleRecallLabel}</span>
              </button>
            </div>
          {/if}
        </div>
      {:else}
        <div class="mt-1.5 flex min-h-0 flex-1 items-center gap-2.5 overflow-hidden">
          <button
            type="button"
            onclick={() => ctrl.handlePortraitClick(bubblePool.length)}
            onpointerenter={(e) => ctrl.handlePortraitPointerEnter(e.currentTarget as HTMLElement)}
            onpointermove={(e) => ctrl.handlePortraitPointerMove(e)}
            onpointerleave={() => ctrl.handlePortraitPointerLeave()}
            aria-label={ctrl.canUseDesktopPet
              ? mascotCopy.slot.stepOutButtonTooltip
              : mascotCopy.slot.tapMascotAriaLabel}
            class={`slot-portrait-btn relative shrink-0 cursor-pointer rounded-[var(--studio-radius-control)] focus-visible:outline-2 focus-visible:outline-accent-cyan ${portraitClass}`}
          >
            <!-- 离位起跳 / 归位着陆瞬间的 SVG 星月声波传送光环与飘散星芒 -->
            {#if (ctrl.steppingOut || ctrl.landingBounce) && !ctrl.reducedMotion}
              <svg
                viewBox="0 0 88 88"
                class={[
                  'pointer-events-none absolute inset-0 z-20 h-full w-full overflow-visible',
                  ctrl.steppingOut ? 'slot-portal-depart' : 'slot-portal-arrive',
                ]}
                aria-hidden="true"
              >
                <ellipse
                  cx="44"
                  cy="74"
                  rx="32"
                  ry="9"
                  fill="none"
                  stroke={activeLedHex}
                  stroke-width="2"
                  stroke-dasharray="7 4"
                />
                <ellipse
                  cx="44"
                  cy="74"
                  rx="20"
                  ry="5.5"
                  fill="none"
                  stroke="var(--color-accent-amber)"
                  stroke-width="1.3"
                  opacity="0.9"
                />
                <polygon
                  points="16,28 17.5,31.5 21,33 17.5,34.5 16,38 14.5,34.5 11,33 14.5,31.5"
                  fill="var(--color-accent-cyan)"
                />
                <polygon
                  points="72,22 73.2,25 76.2,26.2 73.2,27.4 72,30.4 70.8,27.4 67.8,26.2 70.8,25"
                  fill="var(--color-accent-amber)"
                />
                <circle cx="24" cy="54" r="2" fill="var(--color-accent-rose)" />
                <circle cx="66" cy="52" r="1.8" fill={activeLedHex} />
              </svg>
            {/if}

            <!-- 独立物理形变动画层（不混用 Tailwind translate/scale 工具类，杜绝双重变换） -->
            <div
              class={[
                'slot-portrait-stage relative h-full w-full',
                !ctrl.reducedMotion && ctrl.steppingOut && 'slot-mia-leap',
                !ctrl.reducedMotion && ctrl.landingBounce && 'slot-mia-land-bounce',
              ]}
            >
              <MascotCharacter
                variant="portrait"
                persona={mascotStore.persona}
                expression={ctrl.expression}
                theme={themeStore.theme}
                ledColorHex={activeLedHex}
                customAvatar={mascotStore.customAvatar}
                vuLevel={ctrl.liveVuLevel}
                audioReactive={mascotStore.audioReactive}
                tapped={mascotStore.tapActive}
                hovered={ctrl.portraitHovered}
                gazeX={ctrl.gazeX}
                gazeY={ctrl.gazeY}
                reducedMotion={ctrl.reducedMotion}
                ariaLabel={displayName}
              />
            </div>

            {#if mascotStore.patrolInviteVisible && ctrl.canUseDesktopPet && !ctrl.steppingOut}
              <span
                class="pointer-events-none absolute -top-0.5 -right-0.5 z-30 flex h-3.5 w-3.5 items-center justify-center rounded-full border border-accent-amber/70 bg-studio-surface text-accent-amber shadow-sm"
                aria-hidden="true"
              >
                <Sparkles class="h-2 w-2" />
              </span>
            {/if}
          </button>

          <div class="flex min-w-0 flex-1 flex-col justify-center overflow-hidden">
            {#if canClickUnmute && !avatarErrorMessage && !ctrl.steppingOut}
              <button
                type="button"
                data-testid="mascot-unmute-line-btn"
                onclick={() => void deviceStore.toggleMute()}
                title={mascotCopy.slot.unmuteSpeakerTooltip}
                class="studio-focus-ring group block w-full cursor-pointer rounded-[var(--studio-radius-control)] text-left transition-colors"
              >
                <span
                  class="line-clamp-2 text-[11px] leading-[15px] text-accent-rose underline decoration-accent-rose/45 underline-offset-2 group-hover:text-studio-ink group-hover:decoration-accent-rose"
                >
                  {displayLine}
                </span>
              </button>
            {:else}
              <p
                class={`line-clamp-2 text-[11px] leading-[15px] ${
                  avatarErrorMessage
                    ? 'text-accent-rose'
                    : ctrl.steppingOut
                      ? 'text-accent-cyan'
                      : 'text-studio-muted'
                }`}
              >
                {displayLine}
              </p>
            {/if}

            <!-- 固定高度 Canvas2D 迷你声波律动条（20Hz VU 流期间 0 次 DOM 变更与重排） -->
            <div
              class="slot-eq-bars mt-1.5 flex h-2.5 shrink-0 items-end"
              aria-label={mascotCopy.slot.audioMeterAriaLabel}
              role="img"
            >
              <canvas
                bind:this={mainEqCanvas}
                data-testid="slot-eq-canvas"
                aria-hidden="true"
                class="slot-eq-canvas block h-2.5 w-[46px]"
              ></canvas>
            </div>
          </div>
        </div>
      {/if}
    {:else}
      <p class="truncate text-[10px] leading-[16px] text-studio-subtle">
        {avatarErrorMessage ?? m.easterEggs.assistantSlot.pureMonitorCollapsedHint}
      </p>
    {/if}
  </div>
</div>

<style>
  .slot-eq-bars {
    contain: layout style paint;
  }

  .slot-eq-canvas {
    contain: strict;
  }

  .slot-portrait-stage {
    transform-origin: 50% 92%;
    transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1), opacity 180ms ease;
  }

  @media (hover: hover) and (pointer: fine) {
    .slot-portrait-btn:hover .slot-portrait-stage {
      transform: scale(1.03);
    }
  }

  .slot-mia-leap {
    animation: slot-leap-out 250ms cubic-bezier(0.22, 1, 0.36, 1) forwards;
  }

  .slot-mia-land-bounce {
    animation: slot-land-bounce 320ms cubic-bezier(0.22, 1.4, 0.36, 1);
  }

  .slot-portal-depart {
    transform-origin: 50% 82%;
    animation: slot-portal-bloom 250ms ease-out forwards;
  }

  .slot-portal-arrive {
    transform-origin: 50% 82%;
    animation: slot-portal-fade 320ms ease-out forwards;
  }

  .slot-portal-spin {
    animation: slot-portal-rotate 3.2s linear infinite;
  }

  .slot-near-home-glow {
    box-shadow:
      0 0 0 1px color-mix(in oklab, var(--color-accent-cyan) 62%, transparent),
      0 0 18px -2px color-mix(in oklab, var(--color-accent-amber) 42%, var(--color-accent-cyan));
    animation: slot-magnet-pulse 1.2s ease-in-out infinite;
  }

  @keyframes slot-leap-out {
    0% {
      transform: translateY(0) scaleX(1) scaleY(1) rotate(0deg);
      opacity: 1;
    }
    28% {
      transform: translateY(3px) scaleX(1.06) scaleY(0.92) rotate(-3deg);
      opacity: 1;
    }
    100% {
      transform: translateY(-18px) scaleX(0.88) scaleY(1.08) rotate(6deg);
      opacity: 0;
    }
  }

  @keyframes slot-land-bounce {
    0% {
      transform: translateY(-10px) scaleX(0.94) scaleY(1.06);
      opacity: 0.72;
    }
    42% {
      transform: translateY(1px) scaleX(1.08) scaleY(0.9);
      opacity: 1;
    }
    74% {
      transform: translateY(-2px) scaleX(0.98) scaleY(1.02);
      opacity: 1;
    }
    100% {
      transform: translateY(0) scaleX(1) scaleY(1);
      opacity: 1;
    }
  }

  @keyframes slot-portal-bloom {
    0% {
      transform: scale(0.55);
      opacity: 0;
    }
    45% {
      transform: scale(1.08);
      opacity: 0.95;
    }
    100% {
      transform: scale(1.25);
      opacity: 0;
    }
  }

  @keyframes slot-portal-fade {
    0% {
      transform: scale(1.18);
      opacity: 0.95;
    }
    100% {
      transform: scale(0.75);
      opacity: 0;
    }
  }

  @keyframes slot-portal-rotate {
    from {
      transform: rotate(0deg);
    }
    to {
      transform: rotate(360deg);
    }
  }

  @keyframes slot-magnet-pulse {
    0%,
    100% {
      box-shadow:
        0 0 0 1px color-mix(in oklab, var(--color-accent-cyan) 58%, transparent),
        0 0 14px -2px color-mix(in oklab, var(--color-accent-cyan) 44%, transparent);
    }
    50% {
      box-shadow:
        0 0 0 1.5px color-mix(in oklab, var(--color-accent-amber) 72%, var(--color-accent-cyan)),
        0 0 22px 0 color-mix(in oklab, var(--color-accent-amber) 46%, var(--color-accent-cyan));
    }
  }

  :global(:root[data-motion-style='minimal']) .slot-mia-leap,
  :global(:root[data-motion-style='minimal']) .slot-mia-land-bounce,
  :global(:root[data-motion-style='minimal']) .slot-portal-depart,
  :global(:root[data-motion-style='minimal']) .slot-portal-arrive,
  :global(:root[data-motion-style='minimal']) .slot-portal-spin,
  :global(:root[data-motion-style='minimal']) .slot-near-home-glow {
    animation: none;
  }
</style>
