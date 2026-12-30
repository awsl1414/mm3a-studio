<script lang="ts">
import { AUDIO_DEFAULTS, PEQ_LIMITS } from '../lib/constants';
import { cascadeMagnitudeDb } from '../lib/peq-math';
import { i18nStore } from '../lib/stores';
import type { PeqBand } from '../lib/types';

interface Props {
  bands: PeqBand[];
  preGainDb?: number;
  sampleRateHz?: number;
  selectedIndex: number;
  onSelect: (index: number) => void;
}

let {
  bands,
  preGainDb = 0,
  sampleRateHz = AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
  selectedIndex,
  onSelect,
}: Props = $props();

const uid = $props.id();
const areaGradId = `${uid}-peq-area`;

const WIDTH = 680;
const HEIGHT = 216;
const PAD_X = 38;
const PAD_Y = 20;
const CURVE_SAMPLE_COUNT = 140;

const FREQ_TICKS = [31, 63, 125, 250, 500, 1_000, 2_000, 4_000, 8_000, 16_000] as const;
const DB_TICKS = [-18, -12, -6, 0, 6, 12] as const;

function freqToX(freq: number): number {
  const safe = Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freq));
  const ratio =
    (Math.log10(safe) - Math.log10(PEQ_LIMITS.FREQ_MIN)) /
    (Math.log10(PEQ_LIMITS.FREQ_MAX) - Math.log10(PEQ_LIMITS.FREQ_MIN));
  return PAD_X + ratio * (WIDTH - PAD_X * 2);
}

function dbToY(db: number): number {
  const clamped = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, db));
  const ratio = (PEQ_LIMITS.GAIN_MAX - clamped) / (PEQ_LIMITS.GAIN_MAX - PEQ_LIMITS.GAIN_MIN);
  return PAD_Y + ratio * (HEIGHT - PAD_Y * 2);
}

function formatFreq(freq: number): string {
  return freq >= 1_000 ? `${freq / 1_000}k` : `${freq}`;
}

const DB_TICK_ITEMS = DB_TICKS.map((db) => ({
  db,
  y: dbToY(db),
  label: db > 0 ? `+${db}` : `${db}`,
}));

const FREQ_TICK_ITEMS = FREQ_TICKS.map((freq) => ({
  freq,
  x: freqToX(freq),
  label: formatFreq(freq),
}));

let m = $derived(i18nStore.m);

let curvePoints = $derived.by(() => {
  const pts: string[] = [];
  const logMin = Math.log10(PEQ_LIMITS.FREQ_MIN);
  const logSpan = Math.log10(PEQ_LIMITS.FREQ_MAX) - logMin;
  for (let i = 0; i <= CURVE_SAMPLE_COUNT; i++) {
    const t = i / CURVE_SAMPLE_COUNT;
    const freq = 10 ** (logMin + t * logSpan);
    const x = freqToX(freq);
    const totalDb = cascadeMagnitudeDb(bands, freq, sampleRateHz) + preGainDb;
    const y = dbToY(totalDb);
    pts.push(`${x.toFixed(1)},${y.toFixed(1)}`);
  }
  return pts.join(' ');
});

let fillPath = $derived.by(() => {
  const zeroY = dbToY(0).toFixed(1);
  const firstX = freqToX(PEQ_LIMITS.FREQ_MIN).toFixed(1);
  const lastX = freqToX(PEQ_LIMITS.FREQ_MAX).toFixed(1);
  return `M ${firstX},${zeroY} L ${curvePoints} L ${lastX},${zeroY} Z`;
});

let bandPoints = $derived(
  bands.map((band) => {
    const totalAtBandFreq = cascadeMagnitudeDb(bands, band.freq_hz, sampleRateHz) + preGainDb;
    return {
      band,
      cx: freqToX(band.freq_hz),
      cy: dbToY(totalAtBandFreq),
      active: band.index === selectedIndex,
      enabled: band.filter_type !== 'Off',
    };
  }),
);
</script>

<div class="rounded-2xl border border-studio-border bg-studio-bg/90 p-3">
  <svg
    viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
    class="h-52 w-full select-none"
    role="img"
    aria-label={m.eq.curve.svgAriaLabel}
  >
    <defs>
      <linearGradient id={areaGradId} x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="var(--color-accent-cyan)" stop-opacity="0.32" />
        <stop offset="50%" stop-color="var(--color-accent-amber)" stop-opacity="0.1" />
        <stop offset="100%" stop-color="var(--color-accent-cyan)" stop-opacity="0.02" />
      </linearGradient>
    </defs>

    {#each DB_TICK_ITEMS as tick (tick.db)}
      <line
        x1={PAD_X}
        y1={tick.y}
        x2={WIDTH - PAD_X}
        y2={tick.y}
        stroke={tick.db === 0 ? 'var(--color-studio-border)' : 'var(--color-studio-border-soft)'}
        stroke-width={tick.db === 0 ? 1.3 : 1}
        stroke-dasharray={tick.db === 0 ? undefined : '3 4'}
      />
      <text
        x={PAD_X - 6}
        y={tick.y + 3}
        text-anchor="end"
        fill="var(--color-studio-subtle)"
        font-size="9.5"
        font-family="var(--font-mono)"
      >
        {tick.label}
      </text>
    {/each}

    {#each FREQ_TICK_ITEMS as tick (tick.freq)}
      <line
        x1={tick.x}
        y1={PAD_Y}
        x2={tick.x}
        y2={HEIGHT - PAD_Y}
        stroke="var(--color-studio-border-soft)"
        stroke-width="1"
      />
      <text
        x={tick.x}
        y={HEIGHT - 4}
        text-anchor="middle"
        fill="var(--color-studio-subtle)"
        font-size="9.5"
        font-family="var(--font-mono)"
      >
        {tick.label}
      </text>
    {/each}

    <path d={fillPath} fill={`url(#${areaGradId})`} />
    <polyline
      points={curvePoints}
      fill="none"
      stroke="var(--color-accent-cyan)"
      stroke-width="2.2"
      stroke-linejoin="round"
    />

    {#each bandPoints as pt (pt.band.index)}
      <g
        role="button"
        tabindex="0"
        aria-label={m.eq.curve.selectBandAriaLabel(pt.band.index + 1, pt.band.freq_hz)}
        onclick={() => onSelect(pt.band.index)}
        onkeydown={(event) => {
          if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault();
            onSelect(pt.band.index);
          }
        }}
        class="cursor-pointer outline-none"
      >
        {#if pt.active}
          <circle
            cx={pt.cx}
            cy={pt.cy}
            r="11"
            fill="var(--color-accent-amber)"
            fill-opacity="0.22"
          />
        {/if}
        <circle
          cx={pt.cx}
          cy={pt.cy}
          r={pt.active ? 6.5 : 5}
          fill={pt.enabled
            ? pt.active
              ? 'var(--color-accent-amber)'
              : 'var(--color-accent-cyan)'
            : 'var(--color-studio-subtle)'}
          stroke="var(--color-studio-bg)"
          stroke-width="2"
        />
        <text
          x={pt.cx}
          y={pt.cy - 10}
          text-anchor="middle"
          fill={pt.active ? 'var(--color-accent-amber)' : 'var(--color-studio-muted)'}
          font-size="9"
          font-family="var(--font-mono)"
        >
          {pt.band.index + 1}
        </text>
      </g>
    {/each}
  </svg>
</div>
