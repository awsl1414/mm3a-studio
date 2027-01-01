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

let openFaqId = $state<string | null>(FAQ_ITEMS[0].id);
let isZh = $derived(siteState.locale === 'zh-CN');

function toggleFaq(id: string) {
  openFaqId = openFaqId === id ? null : id;
}
</script>

<section id="faq" class="border-t border-[var(--border)] py-16 sm:py-24">
  <div class="mx-auto max-w-[920px] px-4 sm:px-6 lg:px-8">
    <div {@attach scrollReveal({ delayMs: 0 })}>
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
        {isZh ? '常见问题' : 'Frequently Asked Questions'}
      </h2>
      <p class="mt-3 text-base text-[var(--ink-secondary)]">
        {#if isZh}
          关于免刷机体验、存储寿命保护、纯蓝牙无线升级与隐私边界的直接回答。
        {:else}
          Straightforward answers on zero-flash use, storage protection, safe wireless updates, and privacy.
        {/if}
      </p>
    </div>

    <div
      class="mt-8 space-y-2.5"
      {@attach scrollReveal({ delayMs: 60 })}
    >
      {#each FAQ_ITEMS as item (item.id)}
        <div
          class="faq-row relative overflow-hidden rounded-[var(--r-inner)] border transition-colors duration-200"
          data-open={openFaqId === item.id ? 'true' : 'false'}
        >
          <span class="faq-active-bar pointer-events-none absolute top-3 bottom-3 left-0 w-[3px] rounded-full" aria-hidden="true"></span>
          <button
            type="button"
            onclick={() => toggleFaq(item.id)}
            aria-expanded={openFaqId === item.id}
            aria-controls={`faq-panel-${item.id}`}
            class="faq-trigger flex w-full cursor-pointer items-center justify-between gap-4 px-5 py-4 text-left"
          >
            <span class="text-balance text-base font-semibold text-[var(--ink)]">
              {pickText(item.question, siteState.locale)}
            </span>
            <span
              class="faq-plus inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)]"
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
              <div class="accordion-content px-5 pb-5 pr-12">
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
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="flex flex-col justify-between gap-8 md:flex-row md:items-start">
      <div class="max-w-[520px]">
        <div class="flex items-center gap-2.5">
          <BrandMark size={26} />
          <span class="text-sm font-semibold text-[var(--ink)]">MM3A Studio</span>
        </div>

        <p class="mt-3 text-xs leading-relaxed text-[var(--ink-secondary)]">
          {#if isZh}
            独立开源社区项目，与水月雨（MOONDROP）官方无隶属或背书关系，所有产品名与商标归各自权利人所有。仓库与安装包不内置官方专有固件文件；应用内支持一键匿名从官方源获取并校验 1.2.5 基线后本地合成，也保留本地离线导入。
          {:else}
            Independent open-source community project, not affiliated with or endorsed by MOONDROP. All product names and trademarks belong to their respective owners. Proprietary firmware binaries are never bundled; the app anonymously fetches and verifies the official 1.2.5 baseline locally with offline import kept as fallback.
          {/if}
        </p>
      </div>

      <div class="flex flex-col gap-3 md:items-end">
        <div class="flex flex-wrap gap-x-6 gap-y-2 text-xs font-medium">
          <a
            href="#compare"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '升级对比' : 'Compare'}</span>
          </a>
          <a
            href="./compare.html"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '完整对照' : 'Full Matrix'}</span>
          </a>
          <a
            href="#platforms"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '多端界面' : 'Platforms'}</span>
          </a>
          <a
            href="#capabilities"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '核心体验' : 'Features'}</span>
          </a>
          <a
            href="#firmware"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '固件选择' : 'Firmware'}</span>
          </a>
          <a
            href="#download"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '免费下载' : 'Download'}</span>
          </a>
          <a
            href="#faq"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '常见问答' : 'FAQ'}</span>
          </a>
          <a
            href="#sponsor"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '赞赏支持' : 'Sponsor'}</span>
          </a>
        </div>

        <div class="flex flex-wrap items-center gap-x-5 gap-y-2 text-xs text-[var(--ink-muted)]">
          <span class="font-medium">{isZh ? '开发者文档与源码：' : 'Developers & Source:'}</span>
          <a
            href={REPO_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>GitHub</span>
            <ArrowUpRight size={13} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={RELEASES_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '发行版' : 'Releases'}</span>
            <ArrowUpRight size={13} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={RELEASES_ALL_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '更新日志' : 'Changelog'}</span>
            <ArrowUpRight size={13} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={DOCS_FEATURE_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '功能清单' : 'Feature List'}</span>
            <ArrowUpRight size={13} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={DOCS_SPEC_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '硬件协议文档' : 'Hardware Spec'}</span>
            <ArrowUpRight size={13} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={ISSUES_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '问题反馈' : 'Issues'}</span>
            <ArrowUpRight size={13} aria-hidden="true" class="footer-link-arrow" />
          </a>
          <a
            href={MOONDROP_HUB_URL}
            target="_blank"
            rel="noopener noreferrer"
            class="footer-link inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
          >
            <span>{isZh ? '水月雨社区' : 'MOONDROP Hub'}</span>
            <ArrowUpRight size={13} aria-hidden="true" class="footer-link-arrow" />
          </a>
        </div>
      </div>
    </div>

    <div
      class="mt-8 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)] pt-6 text-xs text-[var(--ink-muted)]"
    >
      <span class="font-metrology">MM3A Studio · MD-SP-007 · Open Source</span>
      <span>{isZh ? '零遥测 · 本地优先 · 面向声学监听而生' : 'Zero Telemetry · Local-First · Built for Precision Monitoring'}</span>
    </div>
  </div>
</footer>

<style>
  .faq-row {
    border-color: var(--border);
    background-color: var(--surface);
  }

  .faq-row[data-open="true"] {
    border-color: color-mix(in srgb, var(--accent) 34%, var(--border));
    box-shadow: var(--shadow-card);
  }

  .faq-active-bar {
    background-color: var(--accent);
    opacity: 0;
    transform: scaleY(0.4);
    transition:
      opacity 220ms var(--ease-out),
      transform 260ms var(--ease-out);
  }

  .faq-row[data-open="true"] .faq-active-bar {
    opacity: 1;
    transform: scaleY(1);
  }

  .faq-trigger {
    transition: background-color 180ms var(--ease-out);
  }

  .faq-plus {
    transition:
      transform 240ms var(--ease-spring-pop),
      background-color 180ms var(--ease-out),
      border-color 180ms var(--ease-out),
      color 180ms var(--ease-out);
  }

  .faq-plus[data-open="true"] {
    transform: rotate(45deg);
    background-color: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 42%, var(--border));
    color: var(--accent);
  }

  .footer-link :global(.footer-link-arrow) {
    transition: transform 200ms var(--ease-out);
  }

  @media (hover: hover) and (pointer: fine) {
    .faq-row[data-open="false"]:hover {
      border-color: var(--border-strong);
      background-color: var(--surface-raised);
    }

    .footer-link:hover :global(.footer-link-arrow) {
      transform: translate3d(2px, -2px, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .faq-active-bar,
    .faq-plus,
    .footer-link :global(.footer-link-arrow) {
      transition-duration: 0.01ms;
    }
  }
</style>
