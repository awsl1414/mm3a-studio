<script lang="ts">
import { AlertTriangle, Info, Mic, Square, Volume2 } from '@lucide/svelte';
import { onMount } from 'svelte';
import { createFlatPeqBands } from '../lib/constants';
import {
  captureRoomLogSweep,
  type RoomSweepAnalysisResult,
  RoomSweepError,
  type RoomSweepPhase,
} from '../lib/room-sweep';
import { deviceStore } from '../lib/stores';
import type { PeqBand } from '../lib/types';
import { useViewActive, useViewI18n } from '../lib/view-active-context';

interface Props {
  onMeasured: (result: RoomSweepAnalysisResult) => void;
}

let { onMeasured }: Props = $props();

let running = $state(false);
let phase = $state<RoomSweepPhase | null>(null);
let progress = $state(0);
let lastResult = $state<RoomSweepAnalysisResult | null>(null);
let sweepError = $state<string | null>(null);
let abortController: AbortController | null = null;
let startedOnline = false;

const isViewActive = useViewActive();
const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let isSpeakerMuted = $derived(deviceStore.isOnline && deviceStore.snapshot.muted);
let hasNonFlatHardwarePeq = $derived(
  deviceStore.isOnline &&
    deviceStore.snapshot.eqPreset === 'CustomPeq' &&
    (Math.abs(deviceStore.snapshot.preGainDb) > 0.05 ||
      deviceStore.snapshot.peqBands.some(
        (b) => b.filter_type !== 'Off' && Math.abs(b.gain_db) > 0.05,
      )),
);
let canAutoBypassPeq = $derived(
  hasNonFlatHardwarePeq && deviceStore.canWritePeqHardware && !deviceStore.flashWearOnPreGain,
);

$effect(() => {
  if (!running) return;
  const active = isViewActive();
  const online = deviceStore.isOnline;
  const muted = deviceStore.snapshot.muted;
  const otaLocked = deviceStore.isOtaLocked;
  if (!active || otaLocked || (startedOnline && (!online || muted))) {
    cancelSweep();
  }
});

onMount(() => {
  return () => {
    abortController?.abort();
    abortController = null;
  };
});

let phaseText = $derived.by(() => {
  const rs = m.eq.autoeq.roomSweep;
  switch (phase) {
    case 'preparing':
      return rs.phasePreparing;
    case 'sweeping':
      return rs.phaseSweeping;
    case 'analyzing':
      return rs.phaseAnalyzing;
    case 'completed':
      return rs.phaseCompleted;
    default:
      return '';
  }
});

function mapSweepError(err: unknown): string {
  const rs = m.eq.autoeq.roomSweep;
  if (err instanceof RoomSweepError) {
    switch (err.code) {
      case 'web_audio_unavailable':
        return rs.errorWebAudioUnavailable;
      case 'mic_permission_denied':
        return rs.errorMicPermissionDenied;
      case 'sweep_aborted':
        return rs.errorSweepAborted;
      case 'signal_too_quiet':
        return rs.errorSignalTooQuiet;
      case 'invalid_recording':
        return rs.errorInvalidRecording;
    }
  }
  return err instanceof Error ? err.message : rs.errorInvalidRecording;
}

async function startSweep(): Promise<void> {
  if (running || deviceStore.isOtaLocked) return;
  if (isSpeakerMuted) {
    sweepError = m.eq.autoeq.roomSweep.mutedGuardWarning;
    return;
  }
  sweepError = null;
  running = true;
  startedOnline = deviceStore.isOnline;
  progress = 0.05;
  phase = 'preparing';
  const ctrl = new AbortController();
  abortController = ctrl;

  // 若当前音箱处于 CustomPeq 且已加载非平直 PEQ，扫频前自动切为临时平直直通（persist=false 仅 RAM），测完或中止后还原，避免二次补偿失真。
  let bypassSnapshot: { bands: PeqBand[]; preGainDb: number } | null = null;
  try {
    if (canAutoBypassPeq) {
      const savedBands = deviceStore.snapshot.peqBands.map((b) => ({ ...b }));
      const savedPreGain = deviceStore.snapshot.preGainDb;
      const flatBands = createFlatPeqBands().slice(0, savedBands.length);
      while (flatBands.length < savedBands.length) {
        flatBands.push({
          index: flatBands.length,
          freq_hz: 1_000,
          q: 1.0,
          gain_db: 0,
          filter_type: 'Off',
        });
      }
      const bypassed = await deviceStore.applyPeqBands(flatBands, 0, false);
      if (bypassed) {
        bypassSnapshot = { bands: savedBands, preGainDb: savedPreGain };
      }
      if (ctrl.signal.aborted) {
        sweepError = m.eq.autoeq.roomSweep.errorSweepAborted;
        phase = null;
        return;
      }
    }

    const result = await captureRoomLogSweep({
      signal: ctrl.signal,
      onProgress: (nextPhase, ratio) => {
        if (ctrl.signal.aborted) return;
        phase = nextPhase;
        progress = Math.max(0, Math.min(1, ratio));
      },
    });
    if (ctrl.signal.aborted) {
      sweepError = m.eq.autoeq.roomSweep.errorSweepAborted;
      phase = null;
      return;
    }
    lastResult = result;
    deviceStore.notify({ kind: 'room_sweep_completed', pointCount: result.points.length });
    onMeasured(result);
  } catch (err) {
    sweepError = mapSweepError(err);
    phase = null;
  } finally {
    if (bypassSnapshot && deviceStore.canWritePeqHardware) {
      await deviceStore.applyPeqBands(bypassSnapshot.bands, bypassSnapshot.preGainDb, false);
    }
    running = false;
    startedOnline = false;
    abortController = null;
  }
}

function cancelSweep(): void {
  abortController?.abort();
}
</script>

<div class="space-y-2.5 rounded-[var(--studio-radius-inner)] border border-studio-border-soft bg-studio-bg/75 p-3">
  <div class="flex flex-wrap items-start justify-between gap-2">
    <div class="min-w-0 flex-1">
      <div class="flex items-center gap-1.5">
        <Mic class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
        <h4 class="text-xs font-semibold text-studio-ink">{m.eq.autoeq.roomSweep.title}</h4>
      </div>
      <p class="mt-0.5 text-[11px] leading-snug text-studio-muted">
        {m.eq.autoeq.roomSweep.subtitle}
      </p>
    </div>

    {#if running}
      <button
        type="button"
        onclick={cancelSweep}
        class="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-accent-rose/55 bg-accent-rose/12 px-2.5 py-1.5 text-[11px] font-semibold text-accent-rose hover:bg-accent-rose/20"
      >
        <Square class="h-3 w-3" />
        <span>{m.eq.autoeq.roomSweep.cancelButton}</span>
      </button>
    {:else}
      <button
        type="button"
        disabled={isSpeakerMuted || deviceStore.isOtaLocked}
        onclick={() => void startSweep()}
        class="studio-focus-ring studio-disabled-surface inline-flex shrink-0 items-center gap-1.5 rounded-full border border-accent-cyan/50 bg-accent-cyan/12 px-2.5 py-1.5 text-[11px] font-semibold text-accent-cyan hover:bg-accent-cyan/20"
      >
        <Mic class="h-3 w-3" />
        <span>{m.eq.autoeq.roomSweep.startButton}</span>
      </button>
    {/if}
  </div>

  <!-- 声学前置安全护栏（低音量提醒 / 静音拦截 / 非平直 PEQ 自动临时直通说明） -->
  <div
    data-testid="room-sweep-safety-notice"
    class="space-y-1.5 rounded-[var(--studio-radius-control)] border border-studio-border-soft bg-studio-surface/75 px-2.5 py-2 text-[11px] leading-snug text-studio-muted"
  >
    <p class="flex items-start gap-1.5">
      <Info class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" />
      <span>{m.eq.autoeq.roomSweep.volumeSafetyHint}</span>
    </p>
    {#if isSpeakerMuted}
      <div class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-control)] border border-accent-amber/45 bg-accent-amber/10 px-2 py-1 text-accent-amber">
        <span class="flex items-center gap-1.5">
          <AlertTriangle class="h-3.5 w-3.5 shrink-0" />
          <span>{m.eq.autoeq.roomSweep.mutedGuardWarning}</span>
        </span>
        <button
          type="button"
          disabled={!deviceStore.canControlMasterVolume}
          onclick={() => void deviceStore.toggleMute()}
          class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1 rounded-full border border-accent-amber/55 bg-studio-surface px-2 py-0.5 text-[10.5px] font-semibold text-accent-amber hover:bg-accent-amber/15"
        >
          <Volume2 class="h-3 w-3" />
          <span>{m.eq.autoeq.roomSweep.unmuteAction}</span>
        </button>
      </div>
    {/if}
    {#if canAutoBypassPeq}
      <p class="flex items-start gap-1.5 text-accent-amber">
        <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0" />
        <span>{m.eq.autoeq.roomSweep.autoBypassPeqNotice}</span>
      </p>
    {/if}
  </div>

  {#if running || phase === 'completed'}
    <div class="space-y-1.5">
      <div class="h-1.5 w-full overflow-hidden rounded-full bg-studio-surface">
        <div
          class="h-full rounded-full bg-accent-cyan transition-[width] duration-150"
          style={`width: ${Math.round(progress * 100)}%`}
        ></div>
      </div>
      <p class="text-[11px] text-studio-muted">{phaseText}</p>
    </div>
  {/if}

  {#if lastResult}
    <div class="space-y-1 rounded-[var(--studio-radius-control)] border border-studio-border-soft bg-studio-surface/70 px-2.5 py-2 text-[11px]">
      <p class="font-mono text-accent-cyan tabular-nums">
        {m.eq.autoeq.roomSweep.metricsLine(
          lastResult.points.length,
          lastResult.estimatedLatencyMs.toFixed(1),
          lastResult.snrEstimateDb.toFixed(1),
          lastResult.peakInputDbfs.toFixed(1),
        )}
      </p>
      {#if lastResult.clippingDetected}
        <p role="alert" class="flex items-start gap-1.5 text-accent-amber">
          <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span>{m.eq.autoeq.roomSweep.clippingWarning}</span>
        </p>
      {/if}
    </div>
  {/if}

  {#if sweepError}
    <p
      role="alert"
      class="rounded-[var(--studio-radius-control)] border border-accent-rose/45 bg-accent-rose/10 px-2.5 py-1.5 text-[11px] text-accent-rose"
    >
      {sweepError}
    </p>
  {/if}
</div>
