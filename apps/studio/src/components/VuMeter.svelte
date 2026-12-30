<script lang="ts">
import { Radio } from '@lucide/svelte';
import { onMount } from 'svelte';
import { VU_METER_CONFIG } from '../lib/constants';
import { deviceStore, i18nStore } from '../lib/stores';

const SEGMENT_INDICES = Array.from({ length: VU_METER_CONFIG.SEGMENTS }, (_, idx) => idx);
const PREVIEW_BALANCE_DIVISOR = 24;
const PREVIEW_PHASE_STEP = 0.32;

let leftLevel = $state(0);
let rightLevel = $state(0);
let leftPeak = $state(0);
let rightPeak = $state(0);
let reducedMotion = $state(false);

function normalizePeak(raw: number): number {
  return Math.max(0, Math.min(1, raw / VU_METER_CONFIG.PEAK_SCALE));
}

function updateLiveFromSnapshot(): void {
  const snap = deviceStore.snapshot;
  if (!snap.connected || snap.muted || snap.masterVolume === 0) {
    leftLevel = 0;
    rightLevel = 0;
    leftPeak = 0;
    rightPeak = 0;
    return;
  }

  if (snap.vu) {
    const nextL = normalizePeak(snap.vu.left_peak);
    const nextR = normalizePeak(snap.vu.right_peak);
    leftLevel = nextL;
    rightLevel = nextR;
    leftPeak = reducedMotion
      ? nextL
      : nextL >= leftPeak
        ? nextL
        : Math.max(nextL, leftPeak - VU_METER_CONFIG.PEAK_DECAY_LIVE);
    rightPeak = reducedMotion
      ? nextR
      : nextR >= rightPeak
        ? nextR
        : Math.max(nextR, rightPeak - VU_METER_CONFIG.PEAK_DECAY_LIVE);
    return;
  }

  // 生产模式下 snap.vu === null 绝不播放假波形，保持静默占位。
  if (!deviceStore.isPreviewMode) {
    leftLevel = 0;
    rightLevel = 0;
    leftPeak = 0;
    rightPeak = 0;
    return;
  }

  if (reducedMotion) {
    const staticLevel = (snap.masterVolume / Math.max(1, snap.masterVolumeMax)) * 0.65;
    leftLevel = staticLevel;
    rightLevel = staticLevel;
    leftPeak = staticLevel;
    rightPeak = staticLevel;
  }
}

/**
 * 响应快照与 reduced-motion 变化，保证无定时器状态下（生产真机推送或 prefers-reduced-motion）
 * 电平读数仍随 snapshot.vu / muted / connected 实时刷新。
 */
$effect(() => {
  void deviceStore.snapshot;
  void deviceStore.isPreviewMode;
  void reducedMotion;
  if (!deviceStore.isPreviewMode || reducedMotion) {
    updateLiveFromSnapshot();
  }
});

onMount(() => {
  reducedMotion =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  let phase = 0;

  const samplePreviewTick = () => {
    const snap = deviceStore.snapshot;
    if (!deviceStore.isPreviewMode || reducedMotion) {
      updateLiveFromSnapshot();
      return;
    }
    if (!snap.connected || snap.muted || snap.masterVolume === 0) {
      leftLevel = 0;
      rightLevel = 0;
      leftPeak = Math.max(0, leftPeak - VU_METER_CONFIG.PEAK_DECAY_SILENT);
      rightPeak = Math.max(0, rightPeak - VU_METER_CONFIG.PEAK_DECAY_SILENT);
      return;
    }

    phase += PREVIEW_PHASE_STEP;
    const volScale = 0.22 + (snap.masterVolume / Math.max(1, snap.masterVolumeMax)) * 0.72;
    const balanceBias = snap.lrBalanceDb / PREVIEW_BALANCE_DIVISOR;
    const rawL = (0.52 + Math.sin(phase) * 0.2 + Math.cos(phase * 2.3) * 0.12) * volScale;
    const rawR = (0.5 + Math.cos(phase * 1.1) * 0.2 + Math.sin(phase * 1.9) * 0.12) * volScale;

    const mixedL = snap.monoDownmix ? (rawL + rawR) / 2 : rawL * (1 - Math.max(0, balanceBias));
    const mixedR = snap.monoDownmix ? (rawL + rawR) / 2 : rawR * (1 + Math.min(0, balanceBias));

    const nextL = Math.min(0.98, Math.max(0.04, snap.lrReverse ? mixedR : mixedL));
    const nextR = Math.min(0.98, Math.max(0.04, snap.lrReverse ? mixedL : mixedR));

    leftLevel = nextL;
    rightLevel = nextR;
    leftPeak =
      nextL >= leftPeak ? nextL : Math.max(nextL, leftPeak - VU_METER_CONFIG.PEAK_DECAY_PREVIEW);
    rightPeak =
      nextR >= rightPeak ? nextR : Math.max(nextR, rightPeak - VU_METER_CONFIG.PEAK_DECAY_PREVIEW);
  };

  samplePreviewTick();
  if (reducedMotion || !deviceStore.isPreviewMode) {
    return;
  }

  let timer: number | null = null;
  const startTimer = () => {
    if (timer !== null) return;
    timer = window.setInterval(samplePreviewTick, VU_METER_CONFIG.POLL_INTERVAL_MS);
  };
  const stopTimer = () => {
    if (timer !== null) {
      window.clearInterval(timer);
      timer = null;
    }
  };

  const handleVisibility = () => {
    if (document.hidden) {
      stopTimer();
    } else {
      samplePreviewTick();
      startTimer();
    }
  };

  if (!document.hidden) {
    startTimer();
  }
  document.addEventListener('visibilitychange', handleVisibility);

  return () => {
    stopTimer();
    document.removeEventListener('visibilitychange', handleVisibility);
  };
});

function segmentClass(index: number, level: number, peak: number): string {
  const threshold = (index + 1) / VU_METER_CONFIG.SEGMENTS;
  const isPeak =
    Math.abs(threshold - peak) < 1 / VU_METER_CONFIG.SEGMENTS &&
    peak > VU_METER_CONFIG.PEAK_MIN_VISIBLE;
  const active = level >= threshold;

  if (!active && !isPeak) return 'bg-studio-elevated/80';
  if (index >= VU_METER_CONFIG.ROSE_THRESHOLD_INDEX) return 'bg-accent-rose';
  if (index >= VU_METER_CONFIG.AMBER_THRESHOLD_INDEX) return 'bg-accent-amber';
  return 'bg-accent-emerald/90';
}

let m = $derived(i18nStore.m);
let isStaticPlaceholder = $derived(
  !deviceStore.isPreviewMode &&
    (!deviceStore.snapshot.connected || deviceStore.snapshot.vu === null),
);
let sampleRateKhz = $derived(
  (deviceStore.snapshot.stream.sampleRateHz / 1_000).toFixed(1).replace(/\.0$/, ''),
);
let displayedCodecLabel = $derived(
  deviceStore.snapshot.connected && deviceStore.snapshot.stream.codecLabel
    ? deviceStore.snapshot.stream.codecLabel
    : m.common.connection.waitingForDevice,
);
let leftDb = $derived(
  leftLevel <= VU_METER_CONFIG.SILENCE_LEVEL_EPSILON
    ? '-∞'
    : `${(VU_METER_CONFIG.FLOOR_DB + leftLevel * Math.abs(VU_METER_CONFIG.FLOOR_DB)).toFixed(1)}`,
);
let rightDb = $derived(
  rightLevel <= VU_METER_CONFIG.SILENCE_LEVEL_EPSILON
    ? '-∞'
    : `${(VU_METER_CONFIG.FLOOR_DB + rightLevel * Math.abs(VU_METER_CONFIG.FLOOR_DB)).toFixed(1)}`,
);
</script>

<section class="studio-section-card rounded-2xl border bg-studio-panel p-4 sm:p-5">
  <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-center gap-2">
      <Radio class="h-4 w-4 text-accent-cyan" />
      <h3 class="text-xs font-semibold uppercase tracking-wider text-studio-muted">
        {m.console.vuMeter.title}
      </h3>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <span
        class="inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/30 bg-accent-cyan/10 px-2.5 py-0.5 font-mono text-[11px] font-medium text-accent-cyan tabular-nums"
      >
        <span class="h-1.5 w-1.5 rounded-full bg-accent-cyan"></span>
        {deviceStore.snapshot.stream.transport} · {deviceStore.snapshot.stream.bitDepth}-bit / {sampleRateKhz} kHz
      </span>
      <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted">
        {displayedCodecLabel}
      </span>
      {#if deviceStore.telemetryCodecLabel}
        <span class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2 py-0.5 font-mono text-[11px] text-accent-amber">
          {m.console.vuMeter.telemetryCodec(deviceStore.telemetryCodecLabel)}
        </span>
      {/if}
      {#if deviceStore.snapshot.vu?.bt_latency_ms !== null && deviceStore.snapshot.vu?.bt_latency_ms !== undefined}
        <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted tabular-nums">
          {m.console.vuMeter.telemetryLatency(deviceStore.snapshot.vu.bt_latency_ms)}
        </span>
      {/if}
      {#if deviceStore.snapshot.vu?.bt_game_mode}
        <span class="rounded-full border border-accent-emerald/40 bg-accent-emerald/12 px-2 py-0.5 font-mono text-[11px] text-accent-emerald">
          {m.console.vuMeter.telemetryGameModeOn}
        </span>
      {/if}
      {#if deviceStore.snapshot.vu?.bt_link_count !== null && deviceStore.snapshot.vu?.bt_link_count !== undefined}
        <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted tabular-nums">
          {m.console.vuMeter.telemetryLinks(deviceStore.snapshot.vu.bt_link_count)}
        </span>
      {/if}
    </div>
  </div>

  {#if isStaticPlaceholder}
    <p class="mb-2.5 rounded-lg border border-studio-border-soft bg-studio-bg/70 px-3 py-1.5 text-[11px] text-studio-muted">
      {deviceStore.snapshot.connected
        ? m.console.vuMeter.unavailableV2Full
        : m.console.vuMeter.unavailableOffline}
    </p>
  {/if}

  <div class="space-y-2.5">
    <div class="flex items-center gap-3">
      <span class="w-9 shrink-0 font-mono text-xs font-semibold text-studio-muted">
        {deviceStore.snapshot.lrReverse ? 'R→L' : 'L'}
      </span>
      <div class="grid flex-1 grid-cols-24 gap-1">
        {#each SEGMENT_INDICES as idx (idx)}
          <div class={`h-2.5 rounded-[2px] transition-colors duration-75 ${segmentClass(idx, leftLevel, leftPeak)}`}></div>
        {/each}
      </div>
      <span
        data-testid="vu-meter-left-db"
        class="w-16 shrink-0 whitespace-nowrap text-right font-mono text-[11px] text-studio-muted tabular-nums"
      >
        {leftDb} dB
      </span>
    </div>

    <div class="flex items-center gap-3">
      <span class="w-9 shrink-0 font-mono text-xs font-semibold text-studio-muted">
        {deviceStore.snapshot.lrReverse ? 'L→R' : 'R'}
      </span>
      <div class="grid flex-1 grid-cols-24 gap-1">
        {#each SEGMENT_INDICES as idx (idx)}
          <div class={`h-2.5 rounded-[2px] transition-colors duration-75 ${segmentClass(idx, rightLevel, rightPeak)}`}></div>
        {/each}
      </div>
      <span
        data-testid="vu-meter-right-db"
        class="w-16 shrink-0 whitespace-nowrap text-right font-mono text-[11px] text-studio-muted tabular-nums"
      >
        {rightDb} dB
      </span>
    </div>
  </div>

  <div class="mt-2 flex items-center justify-between pl-12 pr-19 font-mono text-[10px] text-studio-subtle tabular-nums">
    <span>-48</span>
    <span>-30</span>
    <span>-18</span>
    <span>-9</span>
    <span>-3</span>
    <span class="text-accent-rose">0 dBFS</span>
  </div>
</section>
