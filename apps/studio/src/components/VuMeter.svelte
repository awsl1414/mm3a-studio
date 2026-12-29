<script lang="ts">
import { Radio } from '@lucide/svelte';
import { studio } from '../lib/studio.svelte';

const SEGMENTS = 24;

let leftLevel = $state(0.58);
let rightLevel = $state(0.54);
let leftPeak = $state(0.72);
let rightPeak = $state(0.68);

$effect(() => {
  let phase = 0;
  const timer = window.setInterval(() => {
    phase += 0.32;
    const snap = studio.snapshot;
    if (snap.muted || snap.masterVolume === 0) {
      leftLevel = Math.max(0, leftLevel * 0.6);
      rightLevel = Math.max(0, rightLevel * 0.6);
      leftPeak = Math.max(leftLevel, leftPeak - 0.04);
      rightPeak = Math.max(rightLevel, rightPeak - 0.04);
      return;
    }

    const volScale = 0.25 + (snap.masterVolume / 100) * 0.72;
    const balanceBias = snap.lrBalanceDb / 24;
    const rawL = (0.55 + Math.sin(phase) * 0.22 + Math.cos(phase * 2.3) * 0.14) * volScale;
    const rawR = (0.53 + Math.cos(phase * 1.1) * 0.22 + Math.sin(phase * 1.9) * 0.14) * volScale;

    const mixedL = snap.monoDownmix ? (rawL + rawR) / 2 : rawL * (1 - Math.max(0, balanceBias));
    const mixedR = snap.monoDownmix ? (rawL + rawR) / 2 : rawR * (1 + Math.min(0, balanceBias));

    const nextL = Math.min(0.98, Math.max(0.05, snap.lrReverse ? mixedR : mixedL));
    const nextR = Math.min(0.98, Math.max(0.05, snap.lrReverse ? mixedL : mixedR));

    leftLevel = nextL;
    rightLevel = nextR;
    leftPeak = nextL >= leftPeak ? nextL : Math.max(nextL, leftPeak - 0.025);
    rightPeak = nextR >= rightPeak ? nextR : Math.max(nextR, rightPeak - 0.025);
  }, 90);

  return () => {
    window.clearInterval(timer);
  };
});

function segmentClass(index: number, level: number, peak: number): string {
  const threshold = (index + 1) / SEGMENTS;
  const isPeak = Math.abs(threshold - peak) < 1 / SEGMENTS && peak > 0.08;
  const active = level >= threshold;

  if (!active && !isPeak) return 'bg-studio-elevated/80';
  if (index >= 20) return 'bg-accent-rose shadow-[0_0_6px_rgba(244,63,94,0.7)]';
  if (index >= 15) return 'bg-accent-amber shadow-[0_0_5px_rgba(245,158,11,0.55)]';
  return 'bg-accent-emerald/90';
}

let leftDb = $derived(leftLevel <= 0.01 ? '-∞' : `${(-48 + leftLevel * 48).toFixed(1)}`);
let rightDb = $derived(rightLevel <= 0.01 ? '-∞' : `${(-48 + rightLevel * 48).toFixed(1)}`);
</script>

<section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
  <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-center gap-2">
      <Radio class="h-4 w-4 text-accent-cyan" />
      <h3 class="text-xs font-semibold uppercase tracking-wider text-studio-muted">
        实时立体声电平表 · VU METER
      </h3>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <span
        class="inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/30 bg-accent-cyan/10 px-2.5 py-0.5 font-mono text-[11px] font-medium text-accent-cyan tabular-nums"
      >
        <span class="h-1.5 w-1.5 rounded-full bg-accent-cyan"></span>
        {studio.snapshot.stream.transport} · {studio.snapshot.stream.bitDepth}-bit / {studio.snapshot.stream.sampleRateKhz} kHz
      </span>
      <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted">
        {studio.snapshot.stream.codecLabel}
      </span>
    </div>
  </div>

  <div class="space-y-2.5">
    <div class="flex items-center gap-3">
      <span class="w-5 font-mono text-xs font-semibold text-studio-muted">
        {studio.snapshot.lrReverse ? 'R→L' : 'L'}
      </span>
      <div class="grid flex-1 grid-cols-24 gap-1">
        {#each Array.from({ length: SEGMENTS }) as _, idx}
          <div class={`h-2.5 rounded-[2px] transition-colors duration-75 ${segmentClass(idx, leftLevel, leftPeak)}`}></div>
        {/each}
      </div>
      <span class="w-12 text-right font-mono text-[11px] text-studio-muted tabular-nums">
        {leftDb} dB
      </span>
    </div>

    <div class="flex items-center gap-3">
      <span class="w-5 font-mono text-xs font-semibold text-studio-muted">
        {studio.snapshot.lrReverse ? 'L→R' : 'R'}
      </span>
      <div class="grid flex-1 grid-cols-24 gap-1">
        {#each Array.from({ length: SEGMENTS }) as _, idx}
          <div class={`h-2.5 rounded-[2px] transition-colors duration-75 ${segmentClass(idx, rightLevel, rightPeak)}`}></div>
        {/each}
      </div>
      <span class="w-12 text-right font-mono text-[11px] text-studio-muted tabular-nums">
        {rightDb} dB
      </span>
    </div>
  </div>

  <div class="mt-2 flex items-center justify-between pl-8 pr-15 font-mono text-[10px] text-studio-subtle tabular-nums">
    <span>-48</span>
    <span>-30</span>
    <span>-18</span>
    <span>-9</span>
    <span>-3</span>
    <span class="text-accent-rose">0 dBFS</span>
  </div>
</section>
