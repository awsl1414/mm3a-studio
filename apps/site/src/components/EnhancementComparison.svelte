<script lang="ts">
import { ArrowRight, ArrowUpRight, Check } from '@lucide/svelte';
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

let summaryRows = $derived(
  COMPARE_SUMMARY_ROWS.map((row) => ({
    row,
    cells: COMPARE_COLUMNS.map((col) => ({
      col,
      cell: row.cells[col.id],
    })),
  })),
);
</script>

<section id="compare" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-20 sm:py-28">
  <div class="mx-auto max-w-[1160px] px-4 sm:px-6 lg:px-8">
    <div
      class="flex flex-col justify-between gap-4 sm:flex-row sm:items-end"
      {@attach scrollReveal({ delayMs: 0 })}
    >
      <div>
        <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.25rem]">
          {isZh ? '3 秒看懂：相比官方升级了什么' : 'At a Glance: Beyond Official'}
        </h2>
        <p class="mt-2.5 text-base text-[var(--ink-secondary)]">
          {isZh
            ? '不刷机也能用，无线升级解锁全部潜力。'
            : 'Works zero-flash out of the box, or unlock everything wirelessly.'}
        </p>
      </div>

      <div class="flex shrink-0 items-center gap-3">
        <SiteTactileButton href="./compare.html" variant="secondary" size="md" iconMotion="forward">
          <span>{isZh ? '完整功能对照' : 'Full Comparison'}</span>
          <ArrowRight size={15} aria-hidden="true" />
        </SiteTactileButton>
      </div>
    </div>

    <!-- 桌面端极简 6 × 4 速览表 -->
    <div
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 50 })}
      class="site-card site-card-spotlight mt-9 hidden overflow-hidden lg:block"
    >
      <table class="w-full table-fixed border-collapse text-left">
        <thead>
          <tr class="border-b border-[var(--border)]">
            <th scope="col" class="w-[16%] px-6 py-4 align-bottom">
              <span class="text-xs font-medium text-[var(--ink-muted)]">
                {isZh ? '维度' : 'Area'}
              </span>
            </th>
            {#each COMPARE_COLUMNS as col (col.id)}
              <th
                scope="col"
                class={[
                  'relative px-5 py-4 align-top',
                  col.id === 'official'
                    ? 'w-[19%]'
                    : col.highlighted
                      ? 'compare-col-flagship w-[25%]'
                      : 'w-[20%]',
                ]}
              >
                {#if col.highlighted}
                  <span class="compare-flagship-beam" aria-hidden="true"></span>
                {/if}
                <div class="flex items-center gap-2">
                  <span
                    class={[
                      'text-sm font-semibold',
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
                <div class="mt-0.5 text-xs font-normal text-[var(--ink-muted)]">
                  {pickText(col.subtitle, siteState.locale)}
                </div>
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each summaryRows as { row, cells } (row.id)}
            <tr class="compare-row border-b border-[var(--border-subtle)] last:border-b-0">
              <th scope="row" class="px-6 py-4 align-middle text-sm font-semibold text-[var(--ink)]">
                {pickText(row.title, siteState.locale)}
              </th>

              {#each cells as { col, cell } (col.id)}
                <td
                  class={[
                    'px-5 py-4 align-middle text-[13px] leading-snug',
                    col.highlighted ? 'compare-col-flagship' : '',
                  ]}
                >
                  {#if cell.checked}
                    <span class="inline-flex items-center gap-2 font-medium text-[var(--ink)]">
                      <Check size={14} strokeWidth={2.5} class="shrink-0 text-[var(--accent)]" aria-hidden="true" />
                      <span>{pickText(cell.text, siteState.locale)}</span>
                    </span>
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

    <!-- 移动端极简速览列表 -->
    <div class="mt-7 grid grid-cols-1 gap-3.5 sm:grid-cols-2 lg:hidden" {@attach scrollReveal({ delayMs: 50 })}>
      {#each summaryRows as { row, cells } (row.id)}
        <article class="site-card p-5">
          <h3 class="m-0 border-b border-[var(--border-subtle)] pb-2.5 text-sm font-semibold text-[var(--ink)]">
            {pickText(row.title, siteState.locale)}
          </h3>
          <dl class="mt-3 mb-0 space-y-2 text-xs">
            {#each cells as { col, cell } (col.id)}
              <div class="flex items-baseline justify-between gap-3">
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
                      ? 'font-semibold text-[var(--ink)]'
                      : cell.muted
                        ? 'text-[var(--ink-muted)]'
                        : 'text-[var(--ink-secondary)]',
                  ]}
                >
                  {pickText(cell.text, siteState.locale)}
                </dd>
              </div>
            {/each}
          </dl>
        </article>
      {/each}
    </div>

    <div class="mt-5 flex flex-wrap items-center justify-between gap-3 text-xs text-[var(--ink-muted)]">
      <span>
        {isZh
          ? '需要查看 5 端全项细粒度对比？前往完整功能对照页。'
          : 'Need the complete platform-by-platform matrix? Open the full comparison page.'}
      </span>
      <a
        href={DOCS_FEATURE_URL}
        target="_blank"
        rel="noopener noreferrer"
        class="inline-flex items-center gap-1 font-medium text-[var(--ink-secondary)] no-underline hover:text-[var(--accent)]"
      >
        <span>{isZh ? '开源功能树 (GitHub)' : 'Feature Tree (GitHub)'}</span>
        <ArrowUpRight size={13} aria-hidden="true" />
      </a>
    </div>
  </div>
</section>

<style>
  .compare-col-flagship {
    background-color: color-mix(in srgb, var(--accent) 5%, transparent);
    border-left: 1px solid color-mix(in srgb, var(--accent) 20%, var(--border));
  }

  .compare-flagship-beam {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    height: 2.5px;
    background: linear-gradient(90deg, var(--accent), var(--warm));
  }

  .compare-row {
    transition: background-color 160ms var(--ease-out);
  }

  @media (hover: hover) and (pointer: fine) {
    .compare-row:hover {
      background-color: color-mix(in srgb, var(--ink) 2%, transparent);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .compare-row {
      transition-duration: 0.01ms;
    }
  }
</style>
