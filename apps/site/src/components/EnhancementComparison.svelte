<script lang="ts">
import {
  ArrowRight,
  ArrowUpRight,
  Check,
  Gauge,
  Layers,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Wifi,
} from '@lucide/svelte';
import {
  COMPARE_COLUMNS,
  COMPARE_SUMMARY_ROWS,
  DOCS_FEATURE_URL,
  pickText,
} from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

let isZh = $derived(siteState.locale === 'zh-CN');

const ROW_ICONS = {
  platforms: Layers,
  peq: SlidersHorizontal,
  stability: Wifi,
  hardware: Gauge,
  community: Sparkles,
  safety: ShieldCheck,
} as const;

let summaryRows = $derived(
  COMPARE_SUMMARY_ROWS.map((row) => ({
    row,
    Icon: ROW_ICONS[row.id],
    cells: COMPARE_COLUMNS.map((col) => ({
      col,
      cell: row.cells[col.id],
    })),
  })),
);
</script>

<section id="compare" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <!-- 顶部标题与右侧「完整功能对比」直达入口 -->
    <div
      class="flex flex-col justify-between gap-5 lg:flex-row lg:items-end"
      {@attach scrollReveal({ delayMs: 0 })}
    >
      <div class="max-w-[660px]">
        <div
          class="mb-3 inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1 text-xs font-medium text-[var(--accent)]"
        >
          <Sparkles size={13} aria-hidden="true" />
          <span>{isZh ? '核心增强速览 · 3 秒看懂差异' : 'Core Upgrades · At a Glance'}</span>
        </div>
        <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
          {isZh ? '相比官方，升级了什么？' : 'What Changes Beyond Official?'}
        </h2>
        <p class="mt-3 text-base text-[var(--ink-secondary)]">
          {#if isZh}
            不想刷机可以直接用，想解锁全部潜力也能一键无线升级。6 项日常核心体验一眼看清区别，详细对比请进完整对照页。
          {:else}
            Use it zero-flash out of the box or unlock everything over wireless Bluetooth—six everyday differences at a glance.
          {/if}
        </p>
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-2.5">
        <SiteTactileButton
          href="./compare.html"
          variant="primary"
          size="md"
          iconMotion="forward"
        >
          <span>{isZh ? '查看完整功能对比' : 'View full feature comparison'}</span>
          <ArrowRight size={15} aria-hidden="true" />
        </SiteTactileButton>
      </div>
    </div>

    <!-- 桌面端 6 行 × 4 列极简高对比速览表（零药丸噪音、零长段落、一眼扫完） -->
    <div
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 60 })}
      class="site-card site-card-spotlight mt-8 hidden overflow-hidden lg:block"
    >
      <table class="w-full table-fixed border-collapse text-left">
        <thead>
          <tr class="border-b border-[var(--border)]">
            <th scope="col" class="w-[17%] px-5 py-4 align-bottom">
              <span class="text-xs font-semibold tracking-wide text-[var(--ink-muted)] uppercase">
                {isZh ? '核心维度' : 'Dimension'}
              </span>
            </th>
            {#each COMPARE_COLUMNS as col (col.id)}
              <th
                scope="col"
                class={[
                  'relative px-4 py-4 align-top',
                  col.id === 'official'
                    ? 'w-[17%]'
                    : col.highlighted
                      ? 'compare-col-flagship w-[26%]'
                      : 'w-[20%]',
                ]}
              >
                {#if col.highlighted}
                  <span class="compare-flagship-beam" aria-hidden="true"></span>
                {/if}
                <div class="flex items-center gap-2">
                  <span
                    class={[
                      'text-sm font-bold',
                      col.id === 'official' ? 'text-[var(--ink-secondary)]' : 'text-[var(--ink)]',
                    ]}
                  >
                    {pickText(col.title, siteState.locale)}
                  </span>
                  {#if col.badge}
                    <span
                      class="inline-flex shrink-0 items-center rounded-full bg-[var(--accent)] px-2 py-0.5 text-[11px] font-semibold text-[var(--on-accent)]"
                    >
                      {pickText(col.badge, siteState.locale)}
                    </span>
                  {/if}
                </div>
                <div class="mt-1 text-xs font-normal text-[var(--ink-muted)]">
                  {pickText(col.subtitle, siteState.locale)}
                </div>
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each summaryRows as { row, Icon, cells } (row.id)}
            <tr class="compare-row border-b border-[var(--border-subtle)] last:border-b-0">
              <th scope="row" class="px-5 py-4 align-middle font-normal">
                <div class="flex items-center gap-2.5">
                  <span
                    class="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-[var(--bg-subtle)] text-[var(--accent)]"
                  >
                    <Icon size={15} aria-hidden="true" />
                  </span>
                  <span class="text-sm font-semibold text-[var(--ink)]">
                    {pickText(row.title, siteState.locale)}
                  </span>
                </div>
              </th>

              {#each cells as { col, cell } (col.id)}
                <td
                  class={[
                    'px-4 py-4 align-middle text-[13px] leading-snug',
                    col.highlighted ? 'compare-col-flagship' : '',
                  ]}
                >
                  {#if cell.checked}
                    <div class="flex items-center gap-2 font-medium text-[var(--ink)]">
                      <span
                        class="inline-flex h-4.5 w-4.5 shrink-0 items-center justify-center rounded-full bg-[var(--accent-soft)] text-[var(--accent)]"
                        aria-hidden="true"
                      >
                        <Check size={12} strokeWidth={2.6} />
                      </span>
                      <span>{pickText(cell.text, siteState.locale)}</span>
                    </div>
                  {:else}
                    <span
                      class={cell.muted
                        ? 'text-[var(--ink-muted)]'
                        : 'text-[var(--ink-secondary)]'}
                    >
                      {pickText(cell.text, siteState.locale)}
                    </span>
                  {/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <!-- 移动端极简速览卡片（6 项紧凑对照，零药丸堆积、零横向溢出） -->
    <div class="mt-6 grid grid-cols-1 gap-3.5 sm:grid-cols-2 lg:hidden" {@attach scrollReveal({ delayMs: 60 })}>
      {#each summaryRows as { row, Icon, cells } (row.id)}
        <article class="site-card p-4">
          <div class="flex items-center gap-2.5 border-b border-[var(--border-subtle)] pb-3">
            <span
              class="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-soft)] text-[var(--accent)]"
            >
              <Icon size={15} aria-hidden="true" />
            </span>
            <h3 class="m-0 text-sm font-bold text-[var(--ink)]">
              {pickText(row.title, siteState.locale)}
            </h3>
          </div>

          <dl class="mt-3 mb-0 space-y-2">
            {#each cells as { col, cell } (col.id)}
              <div
                class={[
                  'flex items-baseline justify-between gap-3 rounded-lg px-2.5 py-1.5 text-xs',
                  col.highlighted ? 'compare-mobile-flagship' : '',
                ]}
              >
                <dt
                  class={[
                    'shrink-0 font-medium',
                    col.highlighted ? 'text-[var(--accent)]' : 'text-[var(--ink-muted)]',
                  ]}
                >
                  {col.id === 'official'
                    ? isZh
                      ? '原厂'
                      : 'Official'
                    : col.id === 'studio-stock'
                      ? isZh
                        ? '免刷机'
                        : 'Stock'
                      : col.id === 'studio-lite'
                        ? 'v2-lite'
                        : 'v2-full'}
                </dt>
                <dd
                  class={[
                    'm-0 text-right',
                    cell.checked
                      ? 'inline-flex items-center gap-1.5 font-semibold text-[var(--ink)]'
                      : cell.muted
                        ? 'text-[var(--ink-muted)]'
                        : 'text-[var(--ink-secondary)]',
                  ]}
                >
                  {#if cell.checked}
                    <Check size={12} strokeWidth={2.6} class="shrink-0 text-[var(--accent)]" aria-hidden="true" />
                  {/if}
                  <span>{pickText(cell.text, siteState.locale)}</span>
                </dd>
              </div>
            {/each}
          </dl>
        </article>
      {/each}
    </div>

    <!-- 表格底部居中完整对照 CTA + GitHub 功能树辅链 -->
    <div
      class="mt-8 flex flex-col items-center justify-center gap-3 sm:flex-row"
      {@attach scrollReveal({ delayMs: 100 })}
    >
      <SiteTactileButton
        href="./compare.html"
        variant="primary"
        size="lg"
        iconMotion="forward"
      >
        <span>{isZh ? '查看完整功能对比' : 'View full feature comparison'}</span>
        <ArrowRight size={16} aria-hidden="true" />
      </SiteTactileButton>

      <SiteTactileButton
        href={DOCS_FEATURE_URL}
        target="_blank"
        rel="noopener noreferrer"
        variant="outline"
        size="lg"
        iconMotion="external"
      >
        <span>{isZh ? '开源功能清单 (GitHub)' : 'Open Feature List (GitHub)'}</span>
        <ArrowUpRight size={15} aria-hidden="true" />
      </SiteTactileButton>
    </div>
  </div>
</section>

<style>
  .compare-col-flagship {
    background-color: color-mix(in srgb, var(--accent) 5.5%, transparent);
    border-left: 1px solid color-mix(in srgb, var(--accent) 22%, var(--border));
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
    background-color: color-mix(in srgb, var(--accent) 8%, transparent);
    border: 1px solid color-mix(in srgb, var(--accent) 26%, transparent);
  }

  .compare-row {
    transition: background-color 160ms var(--ease-out);
  }

  @media (hover: hover) and (pointer: fine) {
    .compare-row:hover {
      background-color: color-mix(in srgb, var(--ink) 2.2%, transparent);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .compare-row {
      transition-duration: 0.01ms;
    }
  }
</style>
