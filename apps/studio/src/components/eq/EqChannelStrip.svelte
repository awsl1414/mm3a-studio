<script lang="ts">
import { ChevronLeft, ChevronRight, Minus, Plus, X } from '@lucide/svelte';
import { FILTER_TYPE_OPTIONS, PEQ_LIMITS } from '../../lib/constants';
import { eqWorkbenchStore, i18nStore } from '../../lib/stores';
import type { FilterType } from '../../lib/types';
import { parseStrictPeqFrequency } from '../../lib/validation';
import { BAND_NODE_COLORS } from './EqFrequencyChart.svelte';

let scrollViewport: HTMLDivElement | null = $state(null);
let canScrollLeft = $state(false);
let canScrollRight = $state(false);

let m = $derived(i18nStore.m);

const GAIN_SPAN = PEQ_LIMITS.GAIN_MAX - PEQ_LIMITS.GAIN_MIN;
// 0 dB 在 [-18, +12] dB 区间中距顶部百分比 = (12 - 0) / 30 = 40%
const ZERO_DB_TOP_PCT = ((PEQ_LIMITS.GAIN_MAX - 0) / GAIN_SPAN) * 100;

function gainToTopPct(gainDb: number): number {
  const clamped = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, gainDb));
  return ((PEQ_LIMITS.GAIN_MAX - clamped) / GAIN_SPAN) * 100;
}

function updateScrollBounds(): void {
  if (!scrollViewport) {
    canScrollLeft = false;
    canScrollRight = false;
    return;
  }
  const { scrollLeft, scrollWidth, clientWidth } = scrollViewport;
  canScrollLeft = scrollLeft > 4;
  canScrollRight = scrollLeft + clientWidth < scrollWidth - 4;
}

$effect(() => {
  // 频段数量变更时重新评估横向滚动按钮可用状态
  void eqWorkbenchStore.bands.length;
  queueMicrotask(updateScrollBounds);
});

function scrollStripBy(delta: number): void {
  scrollViewport?.scrollBy({ left: delta, behavior: 'smooth' });
}

function stepGain(index: number, delta: number): void {
  const band = eqWorkbenchStore.bands[index];
  if (!band) return;
  const next = Math.max(
    PEQ_LIMITS.GAIN_MIN,
    Math.min(PEQ_LIMITS.GAIN_MAX, Math.round((band.gain_db + delta) * 10) / 10),
  );
  eqWorkbenchStore.updateBand(index, { gain_db: next }, true);
}

function stepFreq(index: number, dir: -1 | 1): void {
  const band = eqWorkbenchStore.bands[index];
  if (!band) return;
  const step = Math.max(1, Math.round(band.freq_hz * 0.05));
  const next = Math.max(
    PEQ_LIMITS.FREQ_MIN,
    Math.min(PEQ_LIMITS.FREQ_MAX, band.freq_hz + dir * step),
  );
  eqWorkbenchStore.updateBand(index, { freq_hz: next }, true);
}

function stepQ(index: number, delta: number): void {
  const band = eqWorkbenchStore.bands[index];
  if (!band) return;
  const next = Math.max(
    PEQ_LIMITS.Q_MIN,
    Math.min(PEQ_LIMITS.Q_MAX, Math.round((band.q + delta) * 100) / 100),
  );
  eqWorkbenchStore.updateBand(index, { q: next }, true);
}

function handleGainInputCommit(index: number, event: Event): void {
  const input = event.currentTarget as HTMLInputElement;
  const band = eqWorkbenchStore.bands[index];
  if (!band) return;
  const parsed = Number(input.value);
  if (!Number.isFinite(parsed)) {
    input.value = band.gain_db.toFixed(1);
    return;
  }
  const clamped = Math.max(
    PEQ_LIMITS.GAIN_MIN,
    Math.min(PEQ_LIMITS.GAIN_MAX, Math.round(parsed * 10) / 10),
  );
  eqWorkbenchStore.updateBand(index, { gain_db: clamped }, true);
  input.value = clamped.toFixed(1);
}

function handleFreqInputCommit(index: number, event: Event): void {
  const input = event.currentTarget as HTMLInputElement;
  const band = eqWorkbenchStore.bands[index];
  if (!band) return;
  const parsed = parseStrictPeqFrequency(input.value);
  if (!parsed.ok) {
    input.value = String(band.freq_hz);
    return;
  }
  eqWorkbenchStore.updateBand(index, { freq_hz: parsed.value }, true);
  input.value = String(parsed.value);
}

function handleQInputCommit(index: number, event: Event): void {
  const input = event.currentTarget as HTMLInputElement;
  const band = eqWorkbenchStore.bands[index];
  if (!band) return;
  const parsed = Number(input.value);
  if (!Number.isFinite(parsed)) {
    input.value = band.q.toFixed(2);
    return;
  }
  const clamped = Math.max(
    PEQ_LIMITS.Q_MIN,
    Math.min(PEQ_LIMITS.Q_MAX, Math.round(parsed * 100) / 100),
  );
  eqWorkbenchStore.updateBand(index, { q: clamped }, true);
  input.value = clamped.toFixed(2);
}

function handleFaderInput(index: number, event: Event): void {
  const value = Number((event.currentTarget as HTMLInputElement).value);
  if (!Number.isFinite(value)) return;
  // 在 ±0.15 dB 范围内轻微吸附至 0.0 dB，提升零点定位手感
  const snapped = Math.abs(value) <= 0.15 ? 0 : Math.round(value * 10) / 10;
  eqWorkbenchStore.updateBand(index, { gain_db: snapped }, false);
}

function handleFilterTypeChange(index: number, event: Event): void {
  const value = (event.currentTarget as HTMLSelectElement).value as FilterType;
  eqWorkbenchStore.updateBand(index, { filter_type: value }, true);
}

function filterPath(type: FilterType): string {
  switch (type) {
    case 'Peaking':
      return 'M 1 10 C 4 10 5 3 8 3 C 11 3 12 10 15 10';
    case 'LowShelf':
      return 'M 1 4 L 5 4 C 7 4 9 10 11 10 L 15 10';
    case 'HighShelf':
      return 'M 1 10 L 5 10 C 7 10 9 4 11 4 L 15 4';
    case 'LowPass':
      return 'M 1 4 L 7 4 C 10 4 12 7 15 12';
    case 'HighPass':
      return 'M 1 12 C 4 7 6 4 9 4 L 15 4';
    case 'Off':
      return 'M 1 7.5 L 15 7.5';
  }
}
let useResponsiveFullGrid = $derived(eqWorkbenchStore.bands.length <= PEQ_LIMITS.BAND_COUNT);
let channelItems = $derived(
  eqWorkbenchStore.bands.map((band, index) => {
    const topPct = gainToTopPct(band.gain_db);
    return {
      band,
      index,
      color: BAND_NODE_COLORS[index % BAND_NODE_COLORS.length],
      selected: index === eqWorkbenchStore.selectedBandIndex,
      active: band.enabled && band.filter_type !== 'Off',
      extended: index >= eqWorkbenchStore.hardwareBandLimit,
      topPct,
      fillTop: Math.min(ZERO_DB_TOP_PCT, topPct),
      fillHeight: Math.abs(topPct - ZERO_DB_TOP_PCT),
    };
  }),
);
</script>

<div data-testid="eq-channel-strip" class="@container relative min-w-0">
  {#if canScrollLeft}
    <button
      type="button"
      aria-label={m.eq.channel.scrollLeftAria}
      onclick={() => scrollStripBy(-256)}
      class="studio-focus-ring absolute top-1/2 left-1 z-20 inline-flex h-8 w-8 -translate-y-1/2 items-center justify-center rounded-full border border-studio-border bg-studio-surface/95 text-studio-ink shadow-md transition-colors hover:border-accent-cyan/60 hover:text-accent-cyan"
    >
      <ChevronLeft class="h-4 w-4" />
    </button>
  {/if}

  {#if canScrollRight}
    <button
      type="button"
      aria-label={m.eq.channel.scrollRightAria}
      onclick={() => scrollStripBy(256)}
      class="studio-focus-ring absolute top-1/2 right-1 z-20 inline-flex h-8 w-8 -translate-y-1/2 items-center justify-center rounded-full border border-studio-border bg-studio-surface/95 text-studio-ink shadow-md transition-colors hover:border-accent-cyan/60 hover:text-accent-cyan"
    >
      <ChevronRight class="h-4 w-4" />
    </button>
  {/if}

  <div
    bind:this={scrollViewport}
    onscroll={updateScrollBounds}
    class={`eq-strip-scroll flex min-w-0 gap-2 overflow-x-auto pb-1.5 ${
      useResponsiveFullGrid
        ? '@[820px]:grid @[820px]:grid-cols-8 @[820px]:overflow-x-visible @[820px]:pb-0'
        : ''
    }`}
  >
    {#each channelItems as item (item.band.id)}
      <div
        data-testid={`eq-channel-band-${item.index}`}
        role="group"
        aria-label={m.eq.curve.selectBandAriaLabel(item.index + 1, item.band.freq_hz)}
        onfocusin={() => eqWorkbenchStore.selectBand(item.index)}
        class={`flex w-[124px] flex-none flex-col rounded-xl border p-2 transition-colors ${
          useResponsiveFullGrid ? '@[820px]:w-auto @[820px]:min-w-0' : ''
        } ${
          item.selected
            ? 'border-accent-cyan/70 bg-studio-surface shadow-sm'
            : item.active
              ? 'border-studio-border-soft bg-studio-bg/85 hover:border-studio-border'
              : 'border-studio-border-soft/80 bg-studio-bg/55 text-studio-disabled hover:border-studio-border'
        }`}
      >
        <!-- 顶部：色点编号选择按钮 + 扩展槽位移除 + 独立启停开关 -->
        <div class="mb-1.5 flex items-center justify-between gap-1">
          <button
            type="button"
            onclick={() => eqWorkbenchStore.selectBand(item.index)}
            class="studio-focus-ring flex min-w-0 items-center gap-1 rounded px-0.5 py-0.5 text-left transition-colors hover:bg-studio-elevated"
          >
            <span
              class="h-2.5 w-2.5 shrink-0 rounded-full"
              style={`background:${item.active ? item.color : 'var(--color-studio-disabled)'};`}
            ></span>
            <span
              class={`font-mono text-[11px] font-bold tabular-nums ${
                item.active ? 'text-studio-ink' : 'text-studio-disabled'
              }`}
            >
              #{item.index + 1}
            </span>
          </button>

          <div class="flex items-center gap-1">
            {#if item.extended}
              <button
                type="button"
                title={m.eq.workbench.removeBand}
                aria-label={`${m.eq.workbench.removeBand} #${item.index + 1}`}
                onclick={() => eqWorkbenchStore.removeBand(item.index)}
                class="inline-flex h-4 w-4 items-center justify-center rounded text-studio-subtle transition-colors hover:bg-accent-rose/15 hover:text-accent-rose"
              >
                <X class="h-3 w-3" />
              </button>
            {/if}

            <button
              type="button"
              role="switch"
              aria-checked={item.band.enabled}
              aria-label={m.eq.channel.enabledAria(item.index + 1)}
              onclick={() => eqWorkbenchStore.toggleBandEnabled(item.index)}
              class={`relative inline-flex h-4 w-7 shrink-0 items-center rounded-full border transition-colors ${
                item.band.enabled
                  ? 'border-accent-cyan/60 bg-accent-cyan/85'
                  : 'border-studio-border bg-studio-elevated'
              }`}
            >
              <span
                class={`inline-block h-2.5 w-2.5 rounded-full transition-transform ${
                  item.band.enabled
                    ? 'translate-x-3.5 bg-studio-on-accent'
                    : 'translate-x-0.5 bg-studio-muted'
                }`}
              ></span>
            </button>
          </div>
        </div>

        {#if item.extended}
          <div class="mb-1.5 truncate rounded bg-accent-amber/12 px-1.5 py-0.5 text-center text-[9.5px] font-medium text-accent-amber">
            {m.eq.channel.extendedSlotBadge}
          </div>
        {/if}

        <!-- 滤波器类型选择器（带迷你形状 SVG） -->
        <div class="mb-2 flex items-center gap-1 rounded-lg border border-studio-border-soft bg-studio-panel/80 px-1.5 py-1">
          <svg
            viewBox="0 0 16 14"
            class="h-3.5 w-4 shrink-0"
            aria-hidden="true"
          >
            <path
              d={filterPath(item.band.filter_type)}
              fill="none"
              stroke={item.active ? item.color : 'var(--color-studio-subtle)'}
              stroke-width="1.6"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          <select
            aria-label={`${m.eq.channel.filterLabel} #${item.index + 1}`}
            value={item.band.filter_type}
            onchange={(e) => handleFilterTypeChange(item.index, e)}
            class={`min-w-0 flex-1 bg-transparent font-mono text-[10.5px] font-medium focus:outline-none ${
              item.active ? 'text-studio-ink' : 'text-studio-disabled'
            }`}
          >
            {#each FILTER_TYPE_OPTIONS as opt (opt.id)}
              <option value={opt.id} class="bg-studio-panel text-studio-ink">
                {opt.short}
              </option>
            {/each}
          </select>
        </div>

        <!-- 精密竖向推子 -->
        <div class="eq-fader-slot relative mx-auto my-1 flex h-[112px] w-full items-center justify-center select-none">
          <!-- 左侧参考 dB 刻度 -->
          <div class="pointer-events-none absolute inset-y-0 left-0.5 flex flex-col justify-between font-mono text-[8.5px] text-studio-subtle tabular-nums">
            <span>+12</span>
            <span>0</span>
            <span>-18</span>
          </div>

          <!-- 推子轨道 -->
          <div class="eq-fader-track-ring relative h-full w-2 rounded-full bg-studio-elevated">
            <!-- 0 dB 中线刻度 -->
            <span
              class="pointer-events-none absolute -right-2 -left-2 h-px bg-studio-border"
              style={`top:${ZERO_DB_TOP_PCT}%;`}
            ></span>

            <!-- 双向彩色增益填充条 -->
            <span
              class="pointer-events-none absolute right-0 left-0 rounded-full transition-[top,height] duration-75"
              style={`top:${item.fillTop}%;height:${Math.max(0, item.fillHeight)}%;background:${
                item.active
                  ? item.band.gain_db >= 0
                    ? item.color
                    : 'var(--color-accent-amber)'
                  : 'var(--color-studio-subtle)'
              };opacity:${item.active ? 0.88 : 0.35};`}
            ></span>

            <!-- 精密金属质感推子帽 -->
            <span
              class="eq-fader-cap pointer-events-none absolute left-1/2 flex h-3.5 w-6 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-md border bg-studio-surface shadow-sm"
              style={`top:${item.topPct}%;border-color:${item.active ? item.color : 'var(--color-studio-border)'};`}
            >
              <span
                class="h-0.5 w-3 rounded-full"
                style={`background:${item.active ? item.color : 'var(--color-studio-subtle)'};`}
              ></span>
            </span>
          </div>

          <!-- 原生可访问竖向 Range 覆盖层（双击归零） -->
          <input
            type="range"
            min={PEQ_LIMITS.GAIN_MIN}
            max={PEQ_LIMITS.GAIN_MAX}
            step="0.1"
            value={item.band.gain_db}
            aria-label={`${m.eq.channel.gainLabel} #${item.index + 1}`}
            onpointerdown={() => {
              eqWorkbenchStore.selectBand(item.index);
              eqWorkbenchStore.beginDragHistory();
            }}
            ondblclick={() => eqWorkbenchStore.updateBand(item.index, { gain_db: 0 }, true)}
            oninput={(e) => handleFaderInput(item.index, e)}
            class="eq-v-fader-input absolute inset-0 z-10 h-full w-full opacity-0"
          />
        </div>

        <!-- 底部三组精细步进器：增益 (dB) / 频率 (Hz) / 品质因数 (Q) -->
        <div class="mt-1.5 space-y-1">
          <!-- Gain (dB) -->
          <div
            title={m.eq.channel.gainLabel}
            class="flex items-center gap-0.5 rounded-md border border-studio-border-soft bg-studio-panel/75 px-1 py-0.5"
          >
            <span
              aria-hidden="true"
              class="w-3.5 shrink-0 font-mono text-[8.5px] font-semibold text-accent-amber/85"
            >
              dB
            </span>
            <button
              type="button"
              aria-label={`-${m.eq.channel.gainLabel} #${item.index + 1}`}
              onclick={() => stepGain(item.index, -0.5)}
              class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded text-studio-subtle hover:bg-studio-elevated hover:text-studio-ink"
            >
              <Minus class="h-2.5 w-2.5" />
            </button>
            <input
              type="text"
              inputmode="decimal"
              value={item.band.gain_db.toFixed(1)}
              aria-label={`${m.eq.channel.gainLabel} #${item.index + 1}`}
              onchange={(e) => handleGainInputCommit(item.index, e)}
              class={`min-w-0 flex-1 bg-transparent text-center font-mono text-[10px] font-semibold tabular-nums focus:outline-none ${
                item.active ? 'text-studio-ink' : 'text-studio-disabled'
              }`}
            />
            <button
              type="button"
              aria-label={`+${m.eq.channel.gainLabel} #${item.index + 1}`}
              onclick={() => stepGain(item.index, 0.5)}
              class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded text-studio-subtle hover:bg-studio-elevated hover:text-studio-ink"
            >
              <Plus class="h-2.5 w-2.5" />
            </button>
          </div>

          <!-- Freq (Hz) -->
          <div
            title={m.eq.channel.freqLabel}
            class="flex items-center gap-0.5 rounded-md border border-studio-border-soft bg-studio-panel/75 px-1 py-0.5"
          >
            <span
              aria-hidden="true"
              class="w-3.5 shrink-0 font-mono text-[8.5px] font-semibold text-accent-cyan/85"
            >
              Hz
            </span>
            <button
              type="button"
              aria-label={`-${m.eq.channel.freqLabel} #${item.index + 1}`}
              onclick={() => stepFreq(item.index, -1)}
              class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded text-studio-subtle hover:bg-studio-elevated hover:text-studio-ink"
            >
              <Minus class="h-2.5 w-2.5" />
            </button>
            <input
              type="text"
              inputmode="numeric"
              value={item.band.freq_hz}
              aria-label={`${m.eq.channel.freqLabel} #${item.index + 1}`}
              onchange={(e) => handleFreqInputCommit(item.index, e)}
              class="min-w-0 flex-1 bg-transparent text-center font-mono text-[10px] text-studio-muted tabular-nums focus:text-studio-ink focus:outline-none"
            />
            <button
              type="button"
              aria-label={`+${m.eq.channel.freqLabel} #${item.index + 1}`}
              onclick={() => stepFreq(item.index, 1)}
              class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded text-studio-subtle hover:bg-studio-elevated hover:text-studio-ink"
            >
              <Plus class="h-2.5 w-2.5" />
            </button>
          </div>

          <!-- Q -->
          <div
            title={m.eq.channel.qLabel}
            class="flex items-center gap-0.5 rounded-md border border-studio-border-soft bg-studio-panel/75 px-1 py-0.5"
          >
            <span
              aria-hidden="true"
              class="w-3.5 shrink-0 font-mono text-[8.5px] font-semibold text-studio-subtle"
            >
              Q
            </span>
            <button
              type="button"
              aria-label={`-${m.eq.channel.qLabel} #${item.index + 1}`}
              onclick={() => stepQ(item.index, -0.1)}
              class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded text-studio-subtle hover:bg-studio-elevated hover:text-studio-ink"
            >
              <Minus class="h-2.5 w-2.5" />
            </button>
            <input
              type="text"
              inputmode="decimal"
              value={item.band.q.toFixed(2)}
              aria-label={`${m.eq.channel.qLabel} #${item.index + 1}`}
              onchange={(e) => handleQInputCommit(item.index, e)}
              class="min-w-0 flex-1 bg-transparent text-center font-mono text-[10px] text-studio-muted tabular-nums focus:text-studio-ink focus:outline-none"
            />
            <button
              type="button"
              aria-label={`+${m.eq.channel.qLabel} #${item.index + 1}`}
              onclick={() => stepQ(item.index, 0.1)}
              class="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded text-studio-subtle hover:bg-studio-elevated hover:text-studio-ink"
            >
              <Plus class="h-2.5 w-2.5" />
            </button>
          </div>
        </div>
      </div>
    {/each}
  </div>
</div>
