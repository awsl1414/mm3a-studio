<script lang="ts">
import { Check, FlaskConical } from '@lucide/svelte';
import type { Component } from 'svelte';
import { FULL_TRACKS, type FullCompareCategory, type FullCompareCell } from '../lib/compare-data';
import { pickText } from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';

interface Props {
  category: FullCompareCategory;
  icon: Component<{ size?: number; 'aria-hidden'?: 'true' | 'false' | boolean }>;
  delayMs?: number;
}

let { category, icon: Icon, delayMs = 20 }: Props = $props();
let isZh = $derived(siteState.locale === 'zh-CN');
</script>

{#snippet renderCell(cell: FullCompareCell)}
  {#if cell.tone === 'none'}
    <span class="text-[var(--ink-muted)]/70">{pickText(cell.text, siteState.locale)}</span>
  {:else if cell.tone === 'muted'}
    <span class="text-[var(--ink-muted)]">{pickText(cell.text, siteState.locale)}</span>
  {:else if cell.tone === 'accent'}
    <span class="inline-flex items-start gap-1.5 font-medium text-[var(--ink)]">
      <span
        class="mt-0.5 inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[var(--accent-soft)] text-[var(--accent)]"
        aria-hidden="true"
      >
        <Check size={11} strokeWidth={2.7} />
      </span>
      <span>{pickText(cell.text, siteState.locale)}</span>
    </span>
  {:else if cell.tone === 'labs'}
    <span class="inline-flex items-start gap-1.5 font-medium text-[var(--warm)]">
      <FlaskConical size={13} class="mt-0.5 shrink-0" aria-hidden="true" />
      <span>{pickText(cell.text, siteState.locale)}</span>
    </span>
  {:else}
    <span class="inline-flex items-start gap-1.5 text-[var(--ink-secondary)]">
      <Check size={13} strokeWidth={2.4} class="mt-0.5 shrink-0 text-[var(--safe)]" aria-hidden="true" />
      <span>{pickText(cell.text, siteState.locale)}</span>
    </span>
  {/if}
{/snippet}

<section id={category.anchor} class="scroll-mt-20">
  <!-- 分组标题 -->
  <div
    class="mb-4 flex flex-col justify-between gap-2 sm:flex-row sm:items-end"
    {@attach scrollReveal({ delayMs })}
  >
    <div class="flex items-start gap-3">
      <span
        class="mt-0.5 inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--surface)] text-[var(--accent)] shadow-xs"
      >
        <Icon size={18} aria-hidden="true" />
      </span>
      <div>
        <div class="flex flex-wrap items-center gap-2">
          <h2 class="m-0 text-xl font-bold tracking-tight text-[var(--ink)] sm:text-2xl">
            {pickText(category.title, siteState.locale)}
          </h2>
          <span
            class="font-metrology rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--ink-muted)]"
          >
            {pickText(category.dimensionTag, siteState.locale)}
          </span>
        </div>
        <p class="mt-1 mb-0 text-sm text-[var(--ink-secondary)]">
          {pickText(category.subtitle, siteState.locale)}
        </p>
      </div>
    </div>
  </div>

  <!-- 桌面端圆角液态玻璃分组表格卡片（窄桌面端支持平滑横向滚动） -->
  <div
    {@attach spotlightCard}
    class="site-card site-card-spotlight hidden overflow-x-auto lg:block"
  >
    <table class="w-full min-w-[920px] table-fixed border-collapse text-left">
      <thead>
        <tr class="border-b border-[var(--border)] bg-[var(--bg-subtle)]/55">
          <th scope="col" class="w-[22%] px-5 py-3.5 text-xs font-semibold text-[var(--ink-muted)]">
            {isZh ? '能力项目' : 'Capability'}
          </th>
          {#each FULL_TRACKS as track (track.id)}
            <th
              scope="col"
              class={[
                'relative px-3.5 py-3.5 text-xs font-bold',
                track.id === 'official'
                  ? 'w-[14%] text-[var(--ink-secondary)]'
                  : track.highlighted
                    ? 'compare-col-flagship w-[18%] text-[var(--ink)]'
                    : track.id === 'v2-debug'
                      ? 'w-[15%] text-[var(--ink)]'
                      : 'w-[15.5%] text-[var(--ink)]',
              ]}
            >
              {#if track.highlighted}
                <span class="compare-flagship-beam" aria-hidden="true"></span>
              {/if}
              <div class="flex items-center gap-1.5">
                <span>{pickText(track.shortTitle, siteState.locale)}</span>
                {#if track.badge}
                  <span
                    class="inline-flex rounded-full bg-[var(--accent)] px-1.5 py-0.25 text-[10px] font-semibold text-[var(--on-accent)]"
                  >
                    {pickText(track.badge, siteState.locale)}
                  </span>
                {/if}
              </div>
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each category.rows as row (row.id)}
          <tr class="compare-row border-b border-[var(--border-subtle)] last:border-b-0">
            <th scope="row" class="px-5 py-3.5 align-top font-normal">
              <div class="text-[13px] font-semibold text-[var(--ink)]">
                {pickText(row.label, siteState.locale)}
              </div>
              {#if row.hint}
                <div class="mt-0.5 text-[11px] leading-snug text-[var(--ink-muted)]">
                  {pickText(row.hint, siteState.locale)}
                </div>
              {/if}
            </th>
            {#each FULL_TRACKS as track (track.id)}
              <td
                class={[
                  'px-3.5 py-3.5 align-top text-xs leading-relaxed',
                  track.highlighted ? 'compare-col-flagship' : '',
                ]}
              >
                {@render renderCell(row.cells[track.id])}
              </td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <!-- 移动端与平板分组卡片（零横向溢出） -->
  <div class="space-y-3 lg:hidden">
    {#each category.rows as row (row.id)}
      <article class="site-card p-4">
        <div class="border-b border-[var(--border-subtle)] pb-2.5">
          <h3 class="m-0 text-sm font-bold text-[var(--ink)]">
            {pickText(row.label, siteState.locale)}
          </h3>
          {#if row.hint}
            <p class="mt-0.5 mb-0 text-[11px] text-[var(--ink-muted)]">
              {pickText(row.hint, siteState.locale)}
            </p>
          {/if}
        </div>

        <dl class="mt-2.5 mb-0 space-y-1.5">
          {#each FULL_TRACKS as track (track.id)}
            <div
              class={[
                'flex items-start justify-between gap-3 rounded-md px-2.5 py-1.5 text-xs',
                track.highlighted ? 'compare-mobile-flagship' : '',
              ]}
            >
              <dt
                class={[
                  'shrink-0 font-medium',
                  track.highlighted ? 'text-[var(--accent)]' : 'text-[var(--ink-muted)]',
                ]}
              >
                {pickText(track.shortTitle, siteState.locale)}
              </dt>
              <dd class="m-0 text-right">
                {@render renderCell(row.cells[track.id])}
              </dd>
            </div>
          {/each}
        </dl>
      </article>
    {/each}
  </div>
</section>

<style>
  .compare-col-flagship {
    background-color: color-mix(in srgb, var(--accent) 5.5%, transparent);
    border-left: 1px solid color-mix(in srgb, var(--accent) 22%, var(--border));
    border-right: 1px solid color-mix(in srgb, var(--accent) 12%, transparent);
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
    border: 1px solid color-mix(in srgb, var(--accent) 24%, transparent);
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
