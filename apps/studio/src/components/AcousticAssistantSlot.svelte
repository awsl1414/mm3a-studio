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
import { onMount } from 'svelte';
import { INPUT_SOURCE_MAP, MASCOT_SLOT_HEIGHTS, VU_METER_CONFIG } from '../lib/constants';
import {
  type MascotDepartureReason,
  PET_MACHINE_CONSTANTS,
  resolveDepartureReason,
  resolveReturnReason,
} from '../lib/mascot-pet-machine';
import {
  formatDepartureNote,
  formatDepartureTag,
  formatReturnLandedNote,
} from '../lib/mascot-reactions';
import {
  aiStore,
  ambientStore,
  deviceStore,
  i18nStore,
  mascotStore,
  otaStore,
  themeStore,
} from '../lib/stores';
import { buildAcousticContextFromSnapshot } from '../lib/stores/ai.svelte';
import type { MascotExpression, MascotSize } from '../lib/types';
import MascotCharacter from './mascot/MascotCharacter.svelte';

interface Props {
  bubblePlacement?: 'top' | 'bottom';
}

let { bubblePlacement = 'top' }: Props = $props();

const EQ_BAR_WEIGHTS = [0.48, 0.78, 1.0, 0.86, 0.68, 0.92, 0.54] as const;
const STEP_OUT_ANIMATION_MS = 250;
const LAND_BOUNCE_MS = 340;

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

let bubbleOpen = $state(false);
let aiBubbleOverride = $state<string | null>(null);
let aiBubbleGen = 0;
let recentAiBubbleLines: string[] = [];
let portraitHovered = $state(false);
let steppingOut = $state(false);
let landingBounce = $state(false);
let slotIdleMs = $state(0);
let liveVuLevel = $state(0);
let wavePhase = $state(0);
let reducedMotion = $state(false);
let gazeX = $state(0);
let gazeY = $state(0);
let slotRoot: HTMLDivElement | null = null;
let stepOutTimer: ReturnType<typeof setTimeout> | null = null;
let landBounceTimer: ReturnType<typeof setTimeout> | null = null;
let prevOutOnDesktop = false;

let m = $derived(i18nStore.m);
let mascotCopy = $derived(m.easterEggs.mascot);
let storyCopy = $derived(m.mascot);
let personaCopy = $derived(mascotCopy.personas[mascotStore.persona]);
let displayName = $derived(mascotStore.name || personaCopy.name);
let canUseDesktopPet = $derived(
  !deviceStore.platform.isMobile && mascotStore.desktopState.supported,
);
let isOutOnDesktop = $derived(canUseDesktopPet && mascotStore.desktopActive);
let nearHomeSlot = $derived(isOutOnDesktop && mascotStore.nearHomeSlot);
let activeLedHex = $derived(INPUT_SOURCE_MAP[deviceStore.snapshot.inputSource].ledColorHex);
let isCompactSlot = $derived(mascotStore.size === 'compact');

let expression = $derived(
  deviceStore.resolveMascotExpression({
    theme: themeStore.theme,
    otaPhase: otaStore.otaProgress.phase,
    vuLevel: liveVuLevel,
    audioReactive: mascotStore.audioReactive,
    tapped: mascotStore.tapActive,
  }),
);

let expressionCopy = $derived(mascotCopy.expressions[expression]);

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
  if (avatarErrorMessage) {
    return avatarErrorMessage;
  }
  if (steppingOut) {
    return storyCopy.slot.departingHint;
  }
  if (!deviceStore.isOnline && expression === 'calm') {
    return m.easterEggs.assistantSlot.offlineStandbyLine;
  }
  if (mascotStore.customGreeting && (expression === 'calm' || expression === 'happy_tap')) {
    return mascotStore.customGreeting;
  }
  if (
    !themeStore.pureMonitorMode &&
    (expression === 'calm' || expression === 'happy_tap' || expression === 'listening')
  ) {
    if (ambientStore.effect === 'festive-seasonal' && ambientStore.activeFestival) {
      return m.easterEggs.festivals[ambientStore.activeFestival].miaLine;
    }
    if (ambientStore.effect !== 'off' && ambientStore.effect !== 'festive-seasonal') {
      return m.easterEggs.ambientMiaLines[ambientStore.effect];
    }
    if (ambientStore.activeFestival && expression === 'calm') {
      return m.easterEggs.festivals[ambientStore.activeFestival].miaLine;
    }
  }
  return expressionCopy.line;
});

let departureTagText = $derived(formatDepartureTag(mascotStore.departureReason, m));

let deskNoteText = $derived.by(() => {
  if (expression === 'ota_escort') {
    return mascotCopy.slot.desktopStatusOta;
  }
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
  aiBubbleOverride ??
    bubblePool[mascotStore.bubbleQuoteIndex % Math.max(1, bubblePool.length)] ??
    expressionCopy.line,
);

let eqBarHeights = $derived(
  EQ_BAR_WEIGHTS.map((weight, idx) => {
    if (!mascotStore.audioReactive || !deviceStore.isOnline || deviceStore.snapshot.muted) {
      return 18;
    }
    if (liveVuLevel <= 0.02) {
      return 20;
    }
    const ripple = reducedMotion ? 1 : 0.72 + Math.sin(wavePhase + idx * 0.95) * 0.28;
    const pct = Math.round(Math.max(20, Math.min(100, liveVuLevel * weight * ripple * 100)));
    return pct;
  }),
);

$effect(() => {
  const snap = deviceStore.snapshot;
  if (
    !snap.connected ||
    snap.muted ||
    snap.masterVolume === 0 ||
    !mascotStore.audioReactive ||
    themeStore.pureMonitorMode
  ) {
    liveVuLevel = 0;
    return;
  }
  if (snap.vu) {
    const raw = Math.max(snap.vu.left_peak, snap.vu.right_peak, snap.vu.average_peak);
    liveVuLevel = Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
  } else if (!deviceStore.isPreviewMode) {
    liveVuLevel = 0;
  }
});

$effect(() => {
  if (themeStore.pureMonitorMode || !mascotStore.interactiveBubble || isOutOnDesktop) {
    bubbleOpen = false;
    aiBubbleOverride = null;
  }
});

$effect(() => {
  const outNow = isOutOnDesktop;
  const phase = mascotStore.transitionPhase;
  if ((prevOutOnDesktop && !outNow) || (!outNow && phase === 'docked_home')) {
    if (!reducedMotion && !themeStore.pureMonitorMode) {
      landingBounce = true;
      if (landBounceTimer) clearTimeout(landBounceTimer);
      landBounceTimer = setTimeout(() => {
        landingBounce = false;
        landBounceTimer = null;
      }, LAND_BOUNCE_MS);
    }
    slotIdleMs = 0;
  }
  prevOutOnDesktop = outNow;
});

onMount(() => {
  reducedMotion =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  const handleDocumentPointerDown = (event: PointerEvent) => {
    if (!bubbleOpen || !slotRoot) return;
    const target = event.target as Node | null;
    if (target && !slotRoot.contains(target)) {
      bubbleOpen = false;
    }
  };

  const handleKeydown = (event: KeyboardEvent) => {
    if (bubbleOpen && event.key === 'Escape') {
      bubbleOpen = false;
    }
  };

  document.addEventListener('pointerdown', handleDocumentPointerDown);
  window.addEventListener('keydown', handleKeydown);

  const timer = setInterval(() => {
    if (!themeStore.pureMonitorMode && !isOutOnDesktop && canUseDesktopPet) {
      slotIdleMs += 160;
      if (
        slotIdleMs >= PET_MACHINE_CONSTANTS.CURIOUS_PATROL_IDLE_MS &&
        !mascotStore.patrolInviteVisible &&
        deviceStore.isOnline
      ) {
        mascotStore.setPatrolInviteVisible(true);
      }
    } else {
      slotIdleMs = 0;
    }

    if (themeStore.pureMonitorMode || !mascotStore.audioReactive || reducedMotion) {
      return;
    }
    const snap = deviceStore.snapshot;
    if (!snap.connected || snap.muted || snap.masterVolume === 0) {
      return;
    }
    wavePhase += 0.55;
    if (deviceStore.isPreviewMode && !snap.vu) {
      const volScale = 0.24 + (snap.masterVolume / Math.max(1, snap.masterVolumeMax)) * 0.66;
      liveVuLevel = Math.max(0, Math.min(1, (0.46 + Math.sin(wavePhase * 0.65) * 0.26) * volScale));
    }
  }, 160);

  return () => {
    document.removeEventListener('pointerdown', handleDocumentPointerDown);
    window.removeEventListener('keydown', handleKeydown);
    clearInterval(timer);
    if (stepOutTimer) {
      clearTimeout(stepOutTimer);
      stepOutTimer = null;
    }
    if (landBounceTimer) {
      clearTimeout(landBounceTimer);
      landBounceTimer = null;
    }
  };
});

function buildSpawnAnchor() {
  if (!slotRoot) return null;
  const rect = slotRoot.getBoundingClientRect();
  return {
    slotX: rect.left,
    slotY: rect.top,
    slotWidth: rect.width,
    slotHeight: rect.height,
    reducedMotion,
  };
}

function resolveCurrentDepartureReason(
  explicit?: MascotDepartureReason | null,
): MascotDepartureReason {
  const ambientActive =
    ambientStore.effect !== 'off' ||
    themeStore.theme === 'sakura-sky' ||
    themeStore.theme === 'vdsf-overdrive';
  return resolveDepartureReason(
    {
      connected: deviceStore.snapshot.connected,
      muted: deviceStore.snapshot.muted,
      vuLevel: liveVuLevel,
      audioReactive: mascotStore.audioReactive,
      activeSection: deviceStore.activeSection,
      otaPhase: otaStore.otaProgress.phase,
      popoverVisible: mascotStore.desktopDockedPopover,
      pureMonitorMode: themeStore.pureMonitorMode,
      ambientActive,
      idleElapsedMs: slotIdleMs,
      now: new Date(),
    },
    explicit,
  );
}

function handleStepOutToDesktop(explicitReason?: MascotDepartureReason): void {
  if (!canUseDesktopPet || steppingOut || themeStore.pureMonitorMode) return;
  bubbleOpen = false;
  portraitHovered = false;
  mascotStore.dismissLandedNotice();
  const anchor = buildSpawnAnchor();
  const reason = resolveCurrentDepartureReason(explicitReason);
  mascotStore.setDepartureReason(reason);
  slotIdleMs = 0;

  if (reducedMotion) {
    void mascotStore.summonToDesktop(anchor, { reason });
    return;
  }

  steppingOut = true;
  if (stepOutTimer) clearTimeout(stepOutTimer);
  stepOutTimer = setTimeout(() => {
    steppingOut = false;
    stepOutTimer = null;
    void mascotStore.summonToDesktop(anchor, { reason });
  }, STEP_OUT_ANIMATION_MS);
}

function handleRecallFromDesktop(): void {
  const reason = resolveReturnReason({
    connected: deviceStore.snapshot.connected,
    muted: deviceStore.snapshot.muted,
    vuLevel: liveVuLevel,
    audioReactive: mascotStore.audioReactive,
    activeSection: deviceStore.activeSection,
    otaPhase: otaStore.otaProgress.phase,
    pureMonitorMode: themeStore.pureMonitorMode,
    now: new Date(),
  });
  void mascotStore.recallFromDesktop({ reason });
}

async function fetchAiBubbleLine(): Promise<void> {
  if (!aiStore.status.enableMascotChat || !aiStore.hasTransport) return;
  const gen = ++aiBubbleGen;
  try {
    const reply = await aiStore.interactMascot({
      interaction: 'pat',
      userMessage: null,
      recentLines: recentAiBubbleLines.slice(-5),
      context: buildAcousticContextFromSnapshot(deviceStore.snapshot, i18nStore.locale),
      allowFallback: true,
    });
    if (gen !== aiBubbleGen || !bubbleOpen || !reply || !reply.text.trim()) return;
    const text = reply.text.trim();
    recentAiBubbleLines = [...recentAiBubbleLines.slice(-4), text];
    aiBubbleOverride = text;
  } catch {
    // 禁用/离线/超时时零阻塞维持本地确定性台词。
  }
}

function handlePortraitClick(): void {
  if (canUseDesktopPet && !isOutOnDesktop) {
    const explicit = mascotStore.patrolInviteVisible ? 'curious_patrol' : undefined;
    handleStepOutToDesktop(explicit);
    return;
  }
  mascotStore.triggerTapReaction();
  if (mascotStore.interactiveBubble) {
    aiBubbleOverride = null;
    mascotStore.cycleBubbleQuote(bubblePool.length);
    bubbleOpen = true;
    void fetchAiBubbleLine();
  }
}

function handlePortraitPointerMove(event: PointerEvent): void {
  if (reducedMotion) return;
  const target = event.currentTarget as HTMLElement;
  const rect = target.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return;
  const nx = ((event.clientX - rect.left) / rect.width - 0.5) * 2;
  const ny = ((event.clientY - rect.top) / rect.height - 0.5) * 2;
  gazeX = nx * 1.9;
  gazeY = ny * 1.3;
}

function handlePortraitPointerLeave(): void {
  portraitHovered = false;
  gazeX = 0;
  gazeY = 0;
}

function handleNextNote(): void {
  mascotStore.triggerTapReaction();
  aiBubbleOverride = null;
  mascotStore.cycleBubbleQuote(bubblePool.length);
  void fetchAiBubbleLine();
}
</script>

<!-- 严格固定像素高度与相对定位锚点：悬停提示、回家气泡与互动弹窗全部脱离文档流，保证 14 视图 Δ = 0 px -->
<div
  bind:this={slotRoot}
  data-testid="studio-assistant-slot"
  class="relative shrink-0"
  style={`height:${slotHeightPx}px;`}
>
  <!-- 悬停立绘时柔和浮现的「走出桌面」玻璃提示气泡（脱离文档流，零布局扰动） -->
  {#if portraitHovered && canUseDesktopPet && !isOutOnDesktop && !themeStore.pureMonitorMode && !bubbleOpen && !landedNoticeText}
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
  {#if landedNoticeText && !isOutOnDesktop && !themeStore.pureMonitorMode && !bubbleOpen}
    <div
      role="status"
      data-testid="mascot-landed-home-bubble"
      class="studio-surface-glass pointer-events-none absolute right-1 bottom-full left-1 z-40 mb-1.5 flex items-start gap-1.5 rounded-2xl border border-accent-cyan/45 bg-studio-surface/94 px-2.5 py-1.5 text-[10.5px] leading-snug text-studio-ink shadow-lg backdrop-blur-md"
    >
      <Sparkles class="mt-0.5 h-3 w-3 shrink-0 text-accent-cyan" />
      <span class="line-clamp-2">{landedNoticeText}</span>
    </div>
  {/if}

  {#if bubbleOpen && mascotStore.interactiveBubble && !themeStore.pureMonitorMode && !isOutOnDesktop}
    <div
      role="dialog"
      aria-label={displayName}
      class={`studio-surface-glass absolute right-0 left-0 z-40 rounded-2xl border border-accent-rose/45 bg-studio-surface/95 p-3 text-studio-ink shadow-xl backdrop-blur-md ${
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
          onclick={() => (bubbleOpen = false)}
          aria-label={mascotCopy.bubble.closeAriaLabel}
          class="shrink-0 rounded p-0.5 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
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
          class="studio-disabled-surface inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 text-[10px] font-medium text-studio-ink transition-colors hover:bg-studio-panel"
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
          onclick={() => {
            deviceStore.activeSection =
              deviceStore.activeSection === 'eq_community' ? 'console' : 'eq_community';
            bubbleOpen = false;
          }}
          class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 text-[10px] font-medium text-studio-ink transition-colors hover:bg-studio-panel"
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
          onclick={handleNextNote}
          class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 text-[10px] font-medium text-studio-muted transition-colors hover:bg-studio-panel hover:text-studio-ink"
        >
          <Sparkles class="h-3 w-3 text-accent-amber" />
          <span>{mascotCopy.bubble.nextNoteAction}</span>
        </button>
      </div>
    </div>
  {/if}

  <div
    class={[
      'flex h-full w-full flex-col justify-between overflow-hidden rounded-xl border bg-studio-bg/85 p-2.5 transition-[border-color,box-shadow] duration-200',
      nearHomeSlot
        ? 'slot-near-home-glow border-accent-cyan/80'
        : 'border-studio-border',
    ]}
  >
    <div class="flex h-5 shrink-0 items-center justify-between gap-1.5">
      <div class="flex min-w-0 items-center gap-1.5">
        <span class="truncate text-[11px] font-semibold text-studio-ink">{displayName}</span>
        <span
          class={`shrink-0 rounded-md border px-1.5 py-0.5 font-mono text-[9px] leading-none font-semibold ${EXPRESSION_CHIP_CLASS[expression]}`}
        >
          {expressionCopy.chip}
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-0.5">
        {#if canUseDesktopPet && !themeStore.pureMonitorMode}
          {#if isOutOnDesktop}
            <button
              type="button"
              data-testid="mascot-recall-btn"
              onclick={handleRecallFromDesktop}
              title={mascotCopy.slot.recallButtonTooltip}
              aria-label={mascotCopy.slot.recallButtonTooltip}
              class="rounded-md p-1 text-accent-cyan transition-colors hover:bg-studio-panel hover:text-studio-ink"
            >
              <ArrowDownLeft class="h-3 w-3" />
            </button>
          {:else}
            <button
              type="button"
              data-testid="mascot-step-out-btn"
              onclick={() => handleStepOutToDesktop()}
              title={mascotCopy.slot.stepOutButtonTooltip}
              aria-label={mascotCopy.slot.stepOutButtonTooltip}
              class="rounded-md p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-accent-cyan"
            >
              <ArrowUpRight class="h-3 w-3" />
            </button>
          {/if}
        {/if}

        <button
          type="button"
          onclick={() => mascotStore.openCustomizer()}
          title={mascotCopy.slot.customizeTooltip}
          aria-label={mascotCopy.slot.customizeTooltip}
          class="rounded-md p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
        >
          <SlidersHorizontal class="h-3 w-3" />
        </button>

        <button
          type="button"
          onclick={() => {
            if (!themeStore.pureMonitorMode && isOutOnDesktop) {
              mascotStore.setReturnReason('pure_monitor');
            }
            themeStore.togglePureMonitorMode();
          }}
          title={themeStore.pureMonitorMode
            ? m.easterEggs.assistantSlot.expandTooltip
            : m.easterEggs.assistantSlot.collapseTooltip}
          aria-label={themeStore.pureMonitorMode
            ? m.easterEggs.assistantSlot.expandTooltip
            : m.easterEggs.assistantSlot.collapseTooltip}
          class="rounded-md p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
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
      {#if isOutOnDesktop}
        <!-- 离位留守小便签（严格等高零跳变，支持拖拽近槽青金磁吸接收态） -->
        <div
          data-testid="mascot-desktop-active-card"
          class={[
            'mt-1.5 flex min-h-0 flex-1 flex-col justify-between overflow-hidden rounded-lg border px-2.5 transition-[border-color,background-color] duration-200',
            isCompactSlot ? 'py-1.5' : 'py-2',
            nearHomeSlot
              ? 'border-accent-cyan/75 bg-accent-cyan/12'
              : 'border-accent-amber/30 bg-studio-panel/60',
          ]}
        >
          {#if nearHomeSlot}
            <div class="flex min-h-0 flex-1 items-center gap-2">
              <div class="relative flex h-7 w-7 shrink-0 items-center justify-center">
                <svg
                  viewBox="0 0 36 36"
                  class={['h-7 w-7 overflow-visible', !reducedMotion && 'slot-portal-spin']}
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
            <div class="flex items-start gap-2">
              <span
                class="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-md border border-accent-amber/40 bg-accent-amber/14 text-accent-amber"
                aria-hidden="true"
              >
                <Music class="h-3 w-3" />
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5">
                  <p class="truncate text-[10.5px] font-semibold text-studio-ink">
                    {storyCopy.slot.noteTitle(displayName)}
                  </p>
                  <span
                    class="shrink-0 rounded border border-accent-cyan/35 bg-accent-cyan/10 px-1 py-0.5 text-[8.5px] leading-none font-medium text-accent-cyan"
                  >
                    {departureTagText}
                  </span>
                </div>
                <p class="mt-0.5 truncate text-[10px] text-studio-muted">
                  {deskNoteText}
                </p>
              </div>
            </div>

            <div class="mt-1 flex items-center justify-between gap-2">
              <div class="flex items-center gap-1.5">
                <span class="relative flex h-2 w-2 shrink-0" aria-hidden="true">
                  {#if !reducedMotion}
                    <span
                      class="absolute inline-flex h-full w-full animate-ping rounded-full opacity-60"
                      style={`background-color:${activeLedHex};`}
                    ></span>
                  {/if}
                  <span
                    class="relative inline-flex h-2 w-2 rounded-full"
                    style={`background-color:${activeLedHex};`}
                  ></span>
                </span>
                <div class="flex h-2 items-end gap-[2.5px]" aria-hidden="true">
                  {#each eqBarHeights.slice(0, 5) as pct, idx (idx)}
                    <span
                      class="w-1 rounded-full transition-[height] duration-150"
                      style={`height:${pct}%; background-color:${activeLedHex}; opacity:${deviceStore.snapshot.muted ? 0.3 : 0.78};`}
                    ></span>
                  {/each}
                </div>
              </div>

              <button
                type="button"
                onclick={handleRecallFromDesktop}
                class="inline-flex shrink-0 items-center gap-1 rounded-lg border border-accent-cyan/45 bg-accent-cyan/12 px-2 py-0.5 text-[10px] font-semibold text-accent-cyan transition-colors hover:bg-accent-cyan/22"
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
            onclick={handlePortraitClick}
            onpointerenter={() => (portraitHovered = true)}
            onpointermove={handlePortraitPointerMove}
            onpointerleave={handlePortraitPointerLeave}
            aria-label={canUseDesktopPet
              ? mascotCopy.slot.stepOutButtonTooltip
              : mascotCopy.slot.tapMascotAriaLabel}
            class={`slot-portrait-btn relative shrink-0 cursor-pointer rounded-2xl focus-visible:outline-2 focus-visible:outline-accent-cyan ${portraitClass}`}
          >
            <!-- 离位起跳 / 归位着陆瞬间的 SVG 星月声波传送光环与飘散星芒 -->
            {#if (steppingOut || landingBounce) && !reducedMotion}
              <svg
                viewBox="0 0 88 88"
                class={[
                  'pointer-events-none absolute inset-0 z-20 h-full w-full overflow-visible',
                  steppingOut ? 'slot-portal-depart' : 'slot-portal-arrive',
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
                !reducedMotion && steppingOut && 'slot-mia-leap',
                !reducedMotion && landingBounce && 'slot-mia-land-bounce',
              ]}
            >
              <MascotCharacter
                variant="portrait"
                persona={mascotStore.persona}
                {expression}
                theme={themeStore.theme}
                ledColorHex={activeLedHex}
                customAvatar={mascotStore.customAvatar}
                vuLevel={liveVuLevel}
                audioReactive={mascotStore.audioReactive}
                tapped={mascotStore.tapActive}
                {gazeX}
                {gazeY}
                {reducedMotion}
                ariaLabel={displayName}
              />
            </div>

            {#if mascotStore.patrolInviteVisible && canUseDesktopPet && !steppingOut}
              <span
                class="pointer-events-none absolute -top-0.5 -right-0.5 z-30 flex h-3.5 w-3.5 items-center justify-center rounded-full border border-accent-amber/70 bg-studio-surface text-accent-amber shadow-sm"
                aria-hidden="true"
              >
                <Sparkles class="h-2 w-2" />
              </span>
            {/if}
          </button>

          <div class="flex min-w-0 flex-1 flex-col justify-center overflow-hidden">
            <p
              class={`line-clamp-2 text-[11px] leading-[15px] ${
                avatarErrorMessage
                  ? 'text-accent-rose'
                  : steppingOut
                    ? 'text-accent-cyan'
                    : 'text-studio-muted'
              }`}
            >
              {displayLine}
            </p>

            <!-- 固定高度迷你声波律动条（绝不撑高或造成行高变化） -->
            <div
              class="mt-1.5 flex h-2.5 shrink-0 items-end gap-[3px]"
              aria-label={mascotCopy.slot.audioMeterAriaLabel}
              role="img"
            >
              {#each eqBarHeights as pct, idx (idx)}
                <span
                  class={`w-1 rounded-full transition-[height] duration-150 ${
                    deviceStore.snapshot.muted
                      ? 'bg-accent-rose/35'
                      : liveVuLevel > 0.05 && mascotStore.audioReactive
                        ? idx % 2 === 0
                          ? 'bg-accent-cyan/80'
                          : 'bg-accent-rose/80'
                        : 'bg-studio-border'
                  }`}
                  style={`height:${pct}%;`}
                ></span>
              {/each}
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

  @media (prefers-reduced-motion: reduce) {
    .slot-mia-leap,
    .slot-mia-land-bounce,
    .slot-portal-depart,
    .slot-portal-arrive,
    .slot-portal-spin,
    .slot-near-home-glow {
      animation: none;
    }
  }
</style>
