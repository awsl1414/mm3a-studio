<script lang="ts">
import { ArrowUpRight, Plus } from '@lucide/svelte';
import {
  DOCS_FEATURE_URL,
  DOCS_SPEC_URL,
  FAQ_ITEMS,
  ISSUES_URL,
  MOONDROP_HUB_URL,
  pickText,
  RELEASES_ALL_URL,
  RELEASES_URL,
  REPO_URL,
} from '../lib/site-data';
import { scrollReveal } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import BrandMark from './BrandMark.svelte';
import SponsorSection from './SponsorSection.svelte';

let openFaqId = $state<string | null>(null);
let isZh = $derived(siteState.locale === 'zh-CN');

function toggleFaq(id: string) {
  openFaqId = openFaqId === id ? null : id;
}
</script>

<section id="faq" class="border-t border-[var(--border)] bg-[var(--bg)] py-20 sm:py-28">
  <div class="mx-auto max-w-[880px] px-4 sm:px-6 lg:px-8">
    <div {@attach scrollReveal({ delayMs: 0 })}>
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.25rem]">
        {isZh ? '常见问题' : 'FAQ'}
      </h2>
      <p class="mt-2.5 text-base text-[var(--ink-secondary)]">
        {isZh
          ? '免刷机、无线升级恢复与隐私边界的直接回答。'
          : 'Direct answers on zero-flash use, wireless updates, and privacy.'}
      </p>
    </div>

    <!-- 清爽细线手风琴列表（默认全部折叠，点击展开，视觉零厚重感） -->
    <div
      class="mt-10 divide-y divide-[var(--border)] border-y border-[var(--border)]"
      {@attach scrollReveal({ delayMs: 50 })}
    >
      {#each FAQ_ITEMS as item (item.id)}
        <div class="faq-item" data-open={openFaqId === item.id ? 'true' : 'false'}>
          <button
            type="button"
            onclick={() => toggleFaq(item.id)}
            aria-expanded={openFaqId === item.id}
            aria-controls={`faq-panel-${item.id}`}
            class="flex w-full cursor-pointer items-center justify-between gap-4 py-4.5 text-left transition-colors hover:text-[var(--accent)]"
          >
            <span class="text-balance text-[15px] font-medium text-[var(--ink)] sm:text-base">
              {pickText(item.question, siteState.locale)}
            </span>
            <span
              class="faq-plus inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-[var(--ink-muted)]"
              data-open={openFaqId === item.id ? 'true' : 'false'}
              aria-hidden="true"
            >
              <Plus size={16} />
            </span>
          </button>

          <div
            id={`faq-panel-${item.id}`}
            class="accordion-panel"
            data-open={openFaqId === item.id ? 'true' : 'false'}
          >
            <div class="accordion-inner">
              <div class="accordion-content pb-5 pr-10">
                <p class="m-0 text-sm leading-relaxed text-[var(--ink-secondary)]">
                  {pickText(item.answer, siteState.locale)}
                </p>
              </div>
            </div>
          </div>
        </div>
      {/each}
    </div>
  </div>
</section>

<SponsorSection />

<footer class="border-t border-[var(--border)] bg-[var(--bg)] py-12">
  <div class="mx-auto max-w-[1160px] px-4 sm:px-6 lg:px-8">
    <div class="flex flex-col justify-between gap-8 md:flex-row md:items-start">
      <div class="max-w-[460px]">
        <div class="flex items-center gap-2.5">
          <BrandMark size={24} />
          <span class="text-sm font-semibold text-[var(--ink)]">MM3A Studio</span>
        </div>

        <p class="mt-3 text-xs leading-relaxed text-[var(--ink-muted)]">
          {#if isZh}
            独立开源社区项目，与水月雨（MOONDROP）官方无隶属关系。仓库与安装包不内置官方专有固件；应用内可一键匿名从官方源获取并校验 1.2.5 基线后本地合成。自定义固件刷写存在固有风险，请自行评估并承担责任。
          {:else}
            Independent open-source community project, not affiliated with MOONDROP. Proprietary firmware is never bundled; the app fetches and verifies the official 1.2.5 baseline locally. Custom firmware flashing carries inherent risk; flash at your own risk.
          {/if}
        </p>
      </div>

      <div class="flex flex-col gap-3 md:items-end">
        <div class="flex flex-wrap gap-x-5 gap-y-2 text-xs font-medium">
          <a href="#compare" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
            {isZh ? '对比' : 'Compare'}
          </a>
          <a href="./compare.html" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
            {isZh ? '完整对照' : 'Full Matrix'}
          </a>
          <a href="#platforms" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
            {isZh ? '多端' : 'Platforms'}
          </a>
          <a href="#capabilities" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
            {isZh ? '体验' : 'Features'}
          </a>
          <a href="#firmware" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
            {isZh ? '固件' : 'Firmware'}
          </a>
          <a href="#download" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
            {isZh ? '下载' : 'Download'}
          </a>
          <a href="#faq" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
            {isZh ? '问答' : 'FAQ'}
          </a>
        </div>

        <div class="flex flex-wrap items-center gap-x-4 gap-y-2 text-xs text-[var(--ink-muted)]">
          <a
            href={REPO_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-0.5 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>GitHub</span>
            <ArrowUpRight size={12} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={RELEASES_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-0.5 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '发行版' : 'Releases'}</span>
            <ArrowUpRight size={12} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={RELEASES_ALL_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-0.5 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '更新日志' : 'Changelog'}</span>
            <ArrowUpRight size={12} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={ISSUES_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-0.5 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>Issues</span>
            <ArrowUpRight size={12} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={MOONDROP_HUB_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-0.5 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>hub.moondroplab.tech</span>
            <ArrowUpRight size={12} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={DOCS_FEATURE_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-0.5 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '功能树' : 'Features'}</span>
            <ArrowUpRight size={12} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={DOCS_SPEC_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-0.5 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '硬件协议' : 'Spec'}</span>
            <ArrowUpRight size={12} aria-hidden="true" class="footer-link-arrow" />
          </a>
        </div>
      </div>
    </div>

    <div
      class="mt-8 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-6 text-xs text-[var(--ink-muted)]"
    >
      <span class="font-metrology">MM3A Studio · MD-SP-007 · MIT</span>
      <span>{isZh ? '零遥测 · 本地优先' : 'Zero Telemetry · Local-First'}</span>
    </div>
  </div>
</footer>

<style>
  .faq-plus {
    transition:
      transform 240ms var(--ease-spring-pop),
      color 180ms var(--ease-out);
  }

  .faq-plus[data-open="true"] {
    transform: rotate(45deg);
    color: var(--accent);
  }

  .footer-link :global(.footer-link-arrow) {
    transition: transform 200ms var(--ease-out);
  }

  @media (hover: hover) and (pointer: fine) {
    .footer-link:hover :global(.footer-link-arrow) {
      transform: translate3d(1.5px, -1.5px, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .faq-plus,
    .footer-link :global(.footer-link-arrow) {
      transition-duration: 0.01ms;
    }
  }
</style>
