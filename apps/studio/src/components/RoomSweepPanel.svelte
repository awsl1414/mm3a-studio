<script lang="ts">
import { AlertTriangle, Mic, Square } from '@lucide/svelte';
import { onMount } from 'svelte';
import {
  captureRoomLogSweep,
  type RoomSweepAnalysisResult,
  RoomSweepError,
  type RoomSweepPhase,
} from '../lib/room-sweep';
import { deviceStore } from '../lib/stores';
import { useViewI18n } from '../lib/view-active-context';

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

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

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
  if (running) return;
  sweepError = null;
  running = true;
  progress = 0.05;
  phase = 'preparing';
  const ctrl = new AbortController();
  abortController = ctrl;

  try {
    const result = await captureRoomLogSweep({
      signal: ctrl.signal,
      onProgress: (nextPhase, ratio) => {
        phase = nextPhase;
        progress = Math.max(0, Math.min(1, ratio));
      },
    });
    lastResult = result;
    deviceStore.notify({ kind: 'room_sweep_completed', pointCount: result.points.length });
    onMeasured(result);
  } catch (err) {
    sweepError = mapSweepError(err);
    phase = null;
  } finally {
    running = false;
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
        onclick={() => void startSweep()}
        class="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-accent-cyan/50 bg-accent-cyan/12 px-2.5 py-1.5 text-[11px] font-semibold text-accent-cyan hover:bg-accent-cyan/20"
      >
        <Mic class="h-3 w-3" />
        <span>{m.eq.autoeq.roomSweep.startButton}</span>
      </button>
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
