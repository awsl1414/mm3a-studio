<script lang="ts">
import { Radio } from '@lucide/svelte';
import { onMount, untrack } from 'svelte';
import { VU_METER_CONFIG } from '../lib/constants';
import { deviceStore, motionStore, themeStore } from '../lib/stores';
import {
  VuMeterCanvasEngine,
  type VuTelemetryInput,
} from '../lib/ui-engines/vu-meter-canvas-engine';
import { createActiveGate, useViewActive, useViewI18n } from '../lib/view-active-context';
import { VU_SCALE_KNOTS } from '../lib/vu-meter-math';

let { embedded = false }: { embedded?: boolean } = $props();

const isViewActive = useViewActive();
const gate = createActiveGate(isViewActive);
const viewI18n = useViewI18n();
let reducedMotion = $derived(motionStore.effectiveSpec.indicatorStrategy === 'instant');
let documentHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
let viewActive = $derived(isViewActive());
let clippingVisible = $state(false);

let canvasWrapEl = $state<HTMLDivElement | null>(null);
let canvasEl = $state<HTMLCanvasElement | null>(null);

const engine = new VuMeterCanvasEngine((visible) => {
  clippingVisible = visible;
});

function buildTelemetryInput(): VuTelemetryInput {
  const snap = deviceStore.snapshot;
  return {
    connected: snap.connected,
    muted: snap.muted,
    masterVolume: snap.masterVolume,
    masterVolumeMax: snap.masterVolumeMax,
    inputSource: snap.inputSource,
    firmwareTrack: snap.firmwareTrack,
    lrBalanceDb: snap.lrBalanceDb,
    monoDownmix: snap.monoDownmix,
    lrReverse: snap.lrReverse,
    isPreviewMode: deviceStore.isPreviewMode,
    reducedMotion,
    vu: deviceStore.vuTelemetry,
  };
}

$effect(() => {
  void deviceStore.vuTelemetry;
  void deviceStore.snapshot;
  const active = viewActive;
  const hidden = documentHidden;
  const instant = reducedMotion;
  untrack(() => {
    engine.setVisibility(active, hidden, instant);
    if (!active || hidden) return;
    const input = buildTelemetryInput();
    if (!input.isPreviewMode || instant || input.vu !== null) {
      engine.updateFromTelemetry(input);
    } else {
      engine.scheduleCanvasFrame(false);
    }
  });
});

$effect(() => {
  if (!viewActive || documentHidden || reducedMotion || !deviceStore.isPreviewMode) return;
  untrack(() => engine.samplePreviewTick(buildTelemetryInput()));
  const timer = window.setInterval(() => {
    engine.samplePreviewTick(buildTelemetryInput());
  }, VU_METER_CONFIG.POLL_INTERVAL_MS);
  return () => window.clearInterval(timer);
});

$effect(() => {
  void [
    themeStore.activeThemeId,
    themeStore.customThemes,
    themeStore.systemScheme,
    themeStore.resolvedScheme,
  ];
  untrack(() => {
    engine.markPaletteDirty();
  });
});

onMount(() => {
  documentHidden = typeof document !== 'undefined' ? document.hidden : false;
  engine.attachCanvas(canvasEl);
  engine.setVisibility(viewActive, documentHidden, reducedMotion);

  const handleVisibility = () => {
    documentHidden = document.hidden;
  };
  document.addEventListener('visibilitychange', handleVisibility);

  let ro: ResizeObserver | null = null;
  if (canvasWrapEl) {
    const initialRect = canvasWrapEl.getBoundingClientRect();
    engine.syncBackingSize(initialRect.width || 320, initialRect.height || 44);
    if (typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver((entries) => {
        const entry = entries[0];
        if (!entry) return;
        engine.syncBackingSize(entry.contentRect.width, entry.contentRect.height);
      });
      ro.observe(canvasWrapEl);
    }
  }

  return () => {
    ro?.disconnect();
    engine.destroy();
    document.removeEventListener('visibilitychange', handleVisibility);
  };
});

let m = $derived(viewI18n.m);
let headerMeta = $derived.by(
  gate(() => {
    const snap = deviceStore.snapshot;
    const vu = deviceStore.vuTelemetry;
    const liveCodec = deviceStore.telemetryCodecLabel;
    const isBt = snap.inputSource === 'Bluetooth';
    return {
      isConnected: snap.connected,
      isOnlineWithoutTelemetry: snap.connected && !deviceStore.isPreviewMode && vu === null,
      transport: snap.stream.transport,
      bitDepth: snap.stream.bitDepth,
      sampleRateKhz: (snap.stream.sampleRateHz / 1_000).toFixed(1).replace(/\.0$/, ''),
      liveTelemetryCodec: liveCodec,
      isBluetoothInput: isBt,
      displayedCodecLabel:
        snap.connected && !(isBt && liveCodec) ? snap.stream.codecLabel || null : null,
      lrReverse: snap.lrReverse,
      btLatencyMs: vu?.bt_latency_ms ?? null,
      btGameMode: Boolean(vu?.bt_game_mode),
      btLinkCount: vu?.bt_link_count ?? null,
    };
  }),
);
</script>

<section
  class={embedded
    ? 'rounded-[var(--studio-radius-inner)] bg-studio-surface p-3.5 sm:p-4'
    : 'studio-section-card rounded-[var(--studio-radius-card)] border bg-studio-panel p-4 sm:p-5'}
>
  <div class={`${embedded ? 'mb-2.5' : 'mb-3'} flex flex-wrap items-center justify-between gap-2`}>
    <div class="flex items-center gap-2">
      <Radio class="h-3.5 w-3.5 text-accent-cyan" />
      <h3 class="text-xs font-semibold tracking-wide text-studio-muted">
        {m.console.vuMeter.title}
      </h3>
      {#if headerMeta.isOnlineWithoutTelemetry}
        <span
          class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2 py-0.5 text-[10px] font-medium text-accent-amber"
        >
          {m.common.requiresTrack.v2Full}
        </span>
      {/if}
      {#if headerMeta.isConnected && clippingVisible}
        <span
          data-testid="vu-meter-clip-badge"
          class="rounded-full border border-accent-rose/45 bg-accent-rose/15 px-2 py-0.5 font-mono text-[10px] font-semibold tracking-wide text-accent-rose"
        >
          {m.console.vuMeter.clipping}
        </span>
      {/if}
    </div>

    {#if headerMeta.isConnected}
      <div class="flex flex-wrap items-center gap-2">
        <span
          data-testid="vu-meter-stream-badge"
          class="inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/30 bg-accent-cyan/10 px-2.5 py-0.5 font-mono text-[11px] font-medium text-accent-cyan tabular-nums"
        >
          <span class="h-1.5 w-1.5 rounded-full bg-accent-cyan"></span>
          {headerMeta.transport} · {headerMeta.bitDepth}-bit / {headerMeta.sampleRateKhz} kHz
        </span>
        {#if headerMeta.displayedCodecLabel}
          <span
            data-testid="vu-meter-codec-badge"
            class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted"
          >
            {headerMeta.displayedCodecLabel}
          </span>
        {/if}
        {#if headerMeta.isBluetoothInput && headerMeta.liveTelemetryCodec}
          <span
            data-testid="vu-meter-telemetry-codec-badge"
            class="rounded-full border border-accent-amber/35 bg-accent-amber/10 px-2 py-0.5 font-mono text-[11px] text-accent-amber"
          >
            {m.console.vuMeter.telemetryCodec(headerMeta.liveTelemetryCodec)}
          </span>
        {/if}
        {#if headerMeta.isBluetoothInput && headerMeta.btLatencyMs !== null}
          <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted tabular-nums">
            {m.console.vuMeter.telemetryLatency(headerMeta.btLatencyMs)}
          </span>
        {/if}
        {#if headerMeta.isBluetoothInput && headerMeta.btGameMode}
          <span class="rounded-full border border-accent-emerald/40 bg-accent-emerald/12 px-2 py-0.5 font-mono text-[11px] text-accent-emerald">
            {m.console.vuMeter.telemetryGameModeOn}
          </span>
        {/if}
        {#if headerMeta.isBluetoothInput && headerMeta.btLinkCount !== null}
          <span class="rounded-full border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-studio-muted tabular-nums">
            {m.console.vuMeter.telemetryLinks(headerMeta.btLinkCount)}
          </span>
        {/if}
      </div>
    {/if}
  </div>

  <div class="grid grid-cols-[2.25rem_minmax(0,1fr)] items-center gap-x-3 gap-y-2.5">
    <span class="font-mono text-xs font-semibold text-studio-muted">
      {headerMeta.lrReverse ? 'R→L' : 'L'}
    </span>

    <div bind:this={canvasWrapEl} class="relative row-span-2 h-[44px] w-full self-center">
      <canvas
        bind:this={canvasEl}
        data-testid="vu-meter-canvas"
        class="block h-[44px] w-full"
        aria-hidden="true"
      ></canvas>
      <!-- 静态单行语义占位供几何/单测探针复用，实时 dB 读数由上方 Canvas 同步绘制，消除 DOM 文本重排 -->
      <span
        data-testid="vu-meter-left-db"
        aria-hidden="true"
        class="pointer-events-none absolute top-0 right-0 block h-4 w-16 overflow-hidden whitespace-nowrap text-right font-mono text-[11px] leading-4 opacity-0 select-none"
      >
        L dB
      </span>
      <span
        data-testid="vu-meter-right-db"
        aria-hidden="true"
        class="pointer-events-none absolute right-0 bottom-0 block h-4 w-16 overflow-hidden whitespace-nowrap text-right font-mono text-[11px] leading-4 opacity-0 select-none"
      >
        R dB
      </span>
    </div>

    <span class="font-mono text-xs font-semibold text-studio-muted">
      {headerMeta.lrReverse ? 'L→R' : 'R'}
    </span>
  </div>

  <!-- 刻度位置与 Canvas 24 段 barWidth 严格同源（ml-12 = 36px 通道标 + 12px 间距，mr-19 = 64px 读数 + 12px 间距） -->
  <div
    data-testid="vu-meter-scale"
    class="relative mt-2 ml-12 mr-19 h-4 font-mono text-[10px] leading-4 text-studio-subtle tabular-nums select-none"
  >
    {#each VU_SCALE_KNOTS as tick (tick.db)}
      {#if tick.db === VU_METER_CONFIG.FLOOR_DB}
        <span
          data-testid={`vu-tick-${tick.db}`}
          class="absolute top-0 left-0 whitespace-nowrap"
        >
          {tick.label}
        </span>
      {:else if tick.db === VU_METER_CONFIG.CEILING_DB}
        <span
          data-testid={`vu-tick-${tick.db}`}
          class="absolute top-0 right-0 whitespace-nowrap text-accent-rose"
        >
          0<span class="hidden sm:inline">&nbsp;dBFS</span>
        </span>
      {:else}
        <span
          data-testid={`vu-tick-${tick.db}`}
          class="absolute top-0 -translate-x-1/2 whitespace-nowrap"
          style={`left: ${(tick.normalized * 100).toFixed(4)}%;`}
        >
          {tick.label}
        </span>
      {/if}
    {/each}
  </div>
</section>
