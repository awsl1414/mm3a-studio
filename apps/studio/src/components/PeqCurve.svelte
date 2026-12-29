<script lang="ts">
import type { PeqBand } from '../lib/types';

interface Props {
  bands: PeqBand[];
  selectedIndex: number;
  onSelect: (index: number) => void;
}

let { bands, selectedIndex, onSelect }: Props = $props();

const WIDTH = 680;
const HEIGHT = 210;
const PAD_X = 36;
const PAD_Y = 20;
const MIN_FREQ = 20;
const MAX_FREQ = 20000;
const MIN_DB = -12;
const MAX_DB = 12;

const FREQ_TICKS = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const DB_TICKS = [-12, -6, 0, 6, 12];

function freqToX(freq: number): number {
  const ratio =
    (Math.log10(freq) - Math.log10(MIN_FREQ)) / (Math.log10(MAX_FREQ) - Math.log10(MIN_FREQ));
  return PAD_X + ratio * (WIDTH - PAD_X * 2);
}

function dbToY(db: number): number {
  const clamped = Math.max(MIN_DB, Math.min(MAX_DB, db));
  const ratio = (MAX_DB - clamped) / (MAX_DB - MIN_DB);
  return PAD_Y + ratio * (HEIGHT - PAD_Y * 2);
}

function formatFreq(freq: number): string {
  return freq >= 1000 ? `${freq / 1000}k` : `${freq}`;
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

function totalGainAt(freq: number): number {
  let sum = 0;
  const logF = Math.log2(freq);
  for (const band of bands) {
    if (!band.enabled) continue;
    const distOct = logF - Math.log2(band.freqHz);
    const bandwidth = Math.max(0.25, 1.45 / Math.max(0.4, band.q));
    const bell = Math.exp(-0.5 * (distOct / bandwidth) ** 2);
    sum += band.gainDb * bell;
  }
  return Math.max(MIN_DB, Math.min(MAX_DB, sum));
}

let curvePoints = $derived.by(() => {
  const samples = 110;
  const pts: string[] = [];
  for (let i = 0; i <= samples; i++) {
    const t = i / samples;
    const freq = 10 ** (Math.log10(MIN_FREQ) + t * (Math.log10(MAX_FREQ) - Math.log10(MIN_FREQ)));
    const x = freqToX(freq);
    const y = dbToY(totalGainAt(freq));
    pts.push(`${x.toFixed(1)},${y.toFixed(1)}`);
  }
  return pts.join(' ');
});

let fillPath = $derived.by(() => {
  const zeroY = dbToY(0).toFixed(1);
  const firstX = freqToX(MIN_FREQ).toFixed(1);
  const lastX = freqToX(MAX_FREQ).toFixed(1);
  return `M ${firstX},${zeroY} L ${curvePoints} L ${lastX},${zeroY} Z`;
});

let bandPoints = $derived(
  bands.map((band) => ({
    band,
    cx: freqToX(band.freqHz),
    cy: dbToY(band.gainDb),
    active: band.index === selectedIndex,
  })),
);
</script>

<div class="rounded-2xl border border-studio-border bg-studio-bg/90 p-3">
  <svg
    viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
    class="h-52 w-full select-none"
    role="img"
    aria-label="8段参数均衡频响曲线预览"
  >
    <defs>
      <linearGradient id="peqAreaGrad" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="#22d3ee" stop-opacity="0.32" />
        <stop offset="50%" stop-color="#f59e0b" stop-opacity="0.08" />
        <stop offset="100%" stop-color="#22d3ee" stop-opacity="0.02" />
      </linearGradient>
    </defs>

    {#each DB_TICK_ITEMS as tick (tick.db)}
      <line
        x1={PAD_X}
        y1={tick.y}
        x2={WIDTH - PAD_X}
        y2={tick.y}
        stroke={tick.db === 0 ? '#40485d' : '#1f2431'}
        stroke-width={tick.db === 0 ? 1.3 : 1}
        stroke-dasharray={tick.db === 0 ? undefined : '3 4'}
      />
      <text
        x={PAD_X - 6}
        y={tick.y + 3}
        text-anchor="end"
        fill="#6e778c"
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
        stroke="#1d222e"
        stroke-width="1"
      />
      <text
        x={tick.x}
        y={HEIGHT - 4}
        text-anchor="middle"
        fill="#6e778c"
        font-size="9.5"
        font-family="var(--font-mono)"
      >
        {tick.label}
      </text>
    {/each}

    <path d={fillPath} fill="url(#peqAreaGrad)" />
    <polyline
      points={curvePoints}
      fill="none"
      stroke="#22d3ee"
      stroke-width="2.2"
      stroke-linejoin="round"
    />

    {#each bandPoints as pt (pt.band.index)}
      <g
        role="button"
        tabindex="0"
        aria-label={`选择第 ${pt.band.index + 1} 段 ${pt.band.freqHz} Hz`}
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
          <circle cx={pt.cx} cy={pt.cy} r="11" fill="rgba(245, 158, 11, 0.22)" />
        {/if}
        <circle
          cx={pt.cx}
          cy={pt.cy}
          r={pt.active ? 6.5 : 5}
          fill={pt.band.enabled ? (pt.active ? '#f59e0b' : '#22d3ee') : '#4b5563'}
          stroke="#0c0d10"
          stroke-width="2"
        />
        <text
          x={pt.cx}
          y={pt.cy - 10}
          text-anchor="middle"
          fill={pt.active ? '#f59e0b' : '#94a3b8'}
          font-size="9"
          font-family="var(--font-mono)"
        >
          {pt.band.index + 1}
        </text>
      </g>
    {/each}
  </svg>
</div>
