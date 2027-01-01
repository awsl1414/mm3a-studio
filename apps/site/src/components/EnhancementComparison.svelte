<script lang="ts">
import {
  Cpu,
  Gauge,
  Layers,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Volume2,
  Wifi,
} from '@lucide/svelte';
import {
  COMPARE_BENCHMARKS,
  COMPARE_COLUMNS,
  COMPARE_DIMENSIONS,
  COMPARE_STATUS_LABELS,
  type CompareStatusLevel,
  pickText,
} from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';

let isZh = $derived(siteState.locale === 'zh-CN');

const LEGEND_ORDER: readonly CompareStatusLevel[] = ['none', 'limited', 'native', 'unlock'];

const DIMENSION_ICONS = {
  platforms: Layers,
  stability: Wifi,
  'acoustics-clean': Volume2,
  'peq-pro': SlidersHorizontal,
  'hardware-precision': Gauge,
  'community-ai': Sparkles,
  'ota-supply': ShieldCheck,
  'desktop-privacy': Cpu,
} as const;

let compareRows = $derived(
  COMPARE_DIMENSIONS.map((row) => ({
    row,
    Icon: DIMENSION_ICONS[row.id],
    columnCells: COMPARE_COLUMNS.map((col) => ({
      col,
      cell: row.cells[col.id],
    })),
  })),
);
</script>

{#snippet statusPill(level: CompareStatusLevel, compact: boolean)}
  <span class={['compare-pill', `compare-pill-${level}`]}>
    {#if level === 'unlock'}
      <svg
        width={compact ? 10 : 11}
        height={compact ? 10 : 11}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2.2"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9L12 3z" />
      </svg>
    {:else if level === 'native'}
      <svg
        width={compact ? 10 : 11}
        height={compact ? 10 : 11}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2.6"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="M20 6 9 17l-5-5" />
      </svg>
    {:else if level === 'limited'}
      <span class="h-1.5 w-1.5 rounded-full bg-current" aria-hidden="true"></span>
    {:else}
      <svg
        width={compact ? 10 : 11}
        height={compact ? 10 : 11}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2.4"
        stroke-linecap="round"
        aria-hidden="true"
      >
        <path d="M5 12h14" />
      </svg>
    {/if}
    <span>{pickText(COMPARE_STATUS_LABELS[level], siteState.locale)}</span>
  </span>
{/snippet}

<section id="compare" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <!-- 顶部标题与状态图例 -->
    <div
      class="flex flex-col justify-between gap-5 lg:flex-row lg:items-end"
      {@attach scrollReveal({ delayMs: 0 })}
    >
      <div class="max-w-[700px]">
        <div
          class="mb-3 inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1 text-xs font-medium text-[var(--accent)]"
        >
          <Sparkles size={13} aria-hidden="true" />
          <span>{isZh ? '相比官方增强了什么？5 秒一眼看懂' : 'What Changed vs. Official? At a Glance'}</span>
        </div>
        <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
          {isZh ? '完整功能增强全景对比' : 'Full Feature Enhancement Panorama'}
        </h2>
        <p class="mt-3 text-base text-[var(--ink-secondary)]">
          {#if isZh}
            覆盖 8 大真实增强维度，清晰区分「免刷机开箱即享」与「自定义固件 v2 硬件解锁」边界，每一项能力均有实测数据与离线仿真支撑。
          {:else}
            All eight verified enhancement dimensions side by side—clearly separating zero-flash software upgrades from custom v2 firmware hardware unlocks.
          {/if}
        </p>
      </div>

      <!-- 状态胶囊图例 -->
      <div
        class="flex flex-wrap items-center gap-2 rounded-2xl border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 text-xs"
        aria-label={isZh ? '状态标识图例' : 'Comparison legend'}
      >
        {#each LEGEND_ORDER as level (level)}
          {@render statusPill(level, false)}
        {/each}
      </div>
    </div>

    <!-- 实测硬核指标条（4 项量化锚点） -->
    <div
      class="mt-7 grid grid-cols-2 gap-3 lg:grid-cols-4"
      {@attach scrollReveal({ delayMs: 40 })}
    >
      {#each COMPARE_BENCHMARKS as item (item.value)}
        <div
          class="rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface)] px-4 py-3.5"
        >
          <div class="font-metrology text-lg font-bold text-[var(--ink)] sm:text-xl">
            {item.value}
          </div>
          <div class="mt-0.5 text-xs text-[var(--ink-secondary)]">
            {pickText(item.label, siteState.locale)}
          </div>
        </div>
      {/each}
    </div>

    <!-- 桌面端 4 列高对比全景矩阵（无横向滚动、旗舰列光学高亮） -->
    <div
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 80 })}
      class="site-card site-card-spotlight mt-6 hidden overflow-hidden lg:block"
    >
      <table class="w-full table-fixed border-collapse text-left">
        <thead>
          <tr class="border-b border-[var(--border)]">
            <th scope="col" class="w-[19%] px-5 py-4 align-bottom">
              <div class="text-xs font-semibold tracking-wide text-[var(--ink-muted)] uppercase">
                {isZh ? '增强维度（8 大项）' : 'Dimension (8 Areas)'}
              </div>
            </th>
            {#each COMPARE_COLUMNS as col (col.id)}
              <th
                scope="col"
                class={[
                  'relative px-4 py-4 align-top',
                  col.id === 'official'
                    ? 'w-[17%]'
                    : col.id === 'studio-full'
                      ? 'compare-col-flagship w-[24%]'
                      : 'w-[20%]',
                ]}
              >
                {#if col.highlighted}
                  <span class="compare-flagship-beam" aria-hidden="true"></span>
                {/if}
                <div class="flex flex-wrap items-center gap-1.5">
                  <span
                    class={[
                      'text-sm font-bold',
                      col.id === 'official' ? 'text-[var(--ink-secondary)]' : 'text-[var(--ink)]',
                    ]}
                  >
                    {pickText(col.title, siteState.locale)}
                  </span>
                </div>
                <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                  {#if col.badge}
                    <span
                      class={[
                        'inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-semibold',
                        col.highlighted
                          ? 'bg-[var(--accent)] text-[var(--on-accent)]'
                          : col.id === 'studio-lite'
                            ? 'bg-[var(--safe-soft)] text-[var(--safe)]'
                            : 'bg-[var(--accent-soft)] text-[var(--accent)]',
                      ]}
                    >
                      {pickText(col.badge, siteState.locale)}
                    </span>
                  {:else}
                    <span class="text-[11px] font-normal text-[var(--ink-muted)]">
                      {pickText(col.subtitle, siteState.locale)}
                    </span>
                  {/if}
                </div>
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each compareRows as { row, Icon, columnCells } (row.id)}
            <tr class="compare-row border-b border-[var(--border-subtle)] last:border-b-0">
              <th scope="row" class="px-5 py-4 align-top font-normal">
                <div class="flex items-start gap-2.5">
                  <span
                    class="mt-0.5 inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-[var(--bg-subtle)] text-[var(--accent)]"
                  >
                    <Icon size={15} aria-hidden="true" />
                  </span>
                  <div class="min-w-0">
                    <div class="text-sm font-semibold text-[var(--ink)]">
                      {pickText(row.title, siteState.locale)}
                    </div>
                    <div class="mt-0.5 text-[11px] leading-snug text-[var(--ink-muted)]">
                      {pickText(row.tagline, siteState.locale)}
                    </div>
                  </div>
                </div>
              </th>

              {#each columnCells as { col, cell } (col.id)}
                <td
                  class={[
                    'px-4 py-4 align-top',
                    col.highlighted ? 'compare-col-flagship' : '',
                  ]}
                >
                  {@render statusPill(cell.level, false)}
                  <p
                    class={[
                      'mt-2 mb-0 text-xs leading-relaxed',
                      cell.level === 'none'
                        ? 'text-[var(--ink-muted)]'
                        : col.highlighted
                          ? 'font-medium text-[var(--ink)]'
                          : 'text-[var(--ink-secondary)]',
                    ]}
                  >
                    {pickText(cell.summary, siteState.locale)}
                  </p>
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <!-- 移动端与平板分组卡片视图（全量 8 维清晰对照，零横向溢出、零切换跳变） -->
    <div class="mt-6 space-y-4 lg:hidden" {@attach scrollReveal({ delayMs: 60 })}>
      {#each compareRows as { row, Icon, columnCells } (row.id)}
        <article class="site-card p-4 sm:p-5">
          <div class="flex items-start gap-3 border-b border-[var(--border-subtle)] pb-3.5">
            <span
              class="mt-0.5 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]"
            >
              <Icon size={16} aria-hidden="true" />
            </span>
            <div class="min-w-0">
              <h3 class="text-base font-bold text-[var(--ink)]">
                {pickText(row.title, siteState.locale)}
              </h3>
              <p class="mt-0.5 mb-0 text-xs text-[var(--ink-muted)]">
                {pickText(row.tagline, siteState.locale)}
              </p>
            </div>
          </div>

          <div class="mt-3.5 grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {#each columnCells as { col, cell } (col.id)}
              <div
                class={[
                  'rounded-[var(--r-inner)] border p-3',
                  col.highlighted
                    ? 'compare-mobile-flagship'
                    : 'border-[var(--border)] bg-[var(--bg-subtle)]',
                ]}
              >
                <div class="flex flex-wrap items-center justify-between gap-1.5">
                  <span class="text-xs font-semibold text-[var(--ink)]">
                    {pickText(col.title, siteState.locale)}
                  </span>
                  {@render statusPill(cell.level, true)}
                </div>
                <p
                  class={[
                    'mt-2 mb-0 text-xs leading-relaxed',
                    cell.level === 'none'
                      ? 'text-[var(--ink-muted)]'
                      : col.highlighted
                        ? 'font-medium text-[var(--ink)]'
                        : 'text-[var(--ink-secondary)]',
                  ]}
                >
                  {pickText(cell.summary, siteState.locale)}
                </p>
              </div>
            {/each}
          </div>
        </article>
      {/each}
    </div>
  </div>
</section>

<style>
  .compare-col-flagship {
    background-color: color-mix(in srgb, var(--accent) 6.5%, transparent);
    border-left: 1px solid color-mix(in srgb, var(--accent) 24%, var(--border));
  }

  .compare-flagship-beam {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    height: 3px;
    background: linear-gradient(90deg, var(--accent), var(--warm));
  }

  .compare-mobile-flagship {
    border-color: color-mix(in srgb, var(--accent) 42%, var(--border));
    background-color: color-mix(in srgb, var(--accent) 8%, var(--surface));
  }

  .compare-row {
    transition: background-color 160ms var(--ease-out);
  }

  @media (hover: hover) and (pointer: fine) {
    .compare-row:hover {
      background-color: color-mix(in srgb, var(--ink) 2.5%, transparent);
    }
  }

  .compare-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    border-radius: var(--r-pill);
    padding: 0.16rem 0.55rem;
    font-size: 11px;
    font-weight: 600;
    line-height: 1.35;
    white-space: nowrap;
  }

  .compare-pill-none {
    background-color: var(--bg-subtle);
    color: var(--ink-muted);
    border: 1px solid var(--border);
  }

  .compare-pill-limited {
    background-color: var(--caution-soft);
    color: var(--caution);
  }

  .compare-pill-native {
    background-color: var(--safe-soft);
    color: var(--safe);
  }

  .compare-pill-unlock {
    background-color: var(--accent-soft);
    color: var(--accent);
    border: 1px solid color-mix(in srgb, var(--accent) 28%, transparent);
  }

  @media (prefers-reduced-motion: reduce) {
    .compare-row {
      transition-duration: 0.01ms;
    }
  }
</style>
