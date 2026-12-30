<script lang="ts">
import { ChevronDown, ExternalLink } from '@lucide/svelte';
import {
  DOCS_FEATURE_URL,
  DOCS_SPEC_URL,
  FAQ_ITEMS,
  pickText,
  RELEASES_ALL_URL,
  RELEASES_URL,
  REPO_URL,
} from '../lib/site-data';
import { siteState } from '../lib/site-state.svelte';
import BrandMark from './BrandMark.svelte';

let openFaqId = $state<string | null>(FAQ_ITEMS[0].id);
let isZh = $derived(siteState.locale === 'zh-CN');

function toggleFaq(id: string) {
  openFaqId = openFaqId === id ? null : id;
}
</script>

<section id="faq" class="border-t border-[var(--border)] py-16 sm:py-24">
  <div class="mx-auto max-w-[920px] px-4 sm:px-6 lg:px-8">
    <div>
      <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
        {isZh ? '常见问题与安全边界' : 'Frequently Asked Questions'}
      </h2>
      <p class="mt-3 text-base text-[var(--ink-secondary)]">
        {#if isZh}
          关于原厂存储保护、蓝牙无线升级、隐私与硬件支持范围的直接说明。
        {:else}
          Direct answers on SPI NOR Flash protection, BLE wireless OTA, privacy, and hardware scope.
        {/if}
      </p>
    </div>

    <div class="mt-8 divide-y divide-[var(--border)] border-y border-[var(--border)]">
      {#each FAQ_ITEMS as item (item.id)}
        <div>
          <button
            type="button"
            onclick={() => toggleFaq(item.id)}
            aria-expanded={openFaqId === item.id}
            aria-controls={`faq-panel-${item.id}`}
            class="pressable flex w-full items-center justify-between gap-4 py-5 text-left"
          >
            <span class="text-base font-semibold text-[var(--ink)]">
              {pickText(item.question, siteState.locale)}
            </span>
            <span
              class={[
                'faq-chevron inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)]',
                openFaqId === item.id ? 'rotate-180' : '',
              ]}
              aria-hidden="true"
            >
              <ChevronDown size={16} />
            </span>
          </button>

          <div
            id={`faq-panel-${item.id}`}
            class="accordion-panel"
            data-open={openFaqId === item.id ? 'true' : 'false'}
          >
            <div class="accordion-inner">
              <p class="m-0 pb-5 pr-10 text-sm leading-relaxed text-[var(--ink-secondary)]">
                {pickText(item.answer, siteState.locale)}
              </p>
            </div>
          </div>
        </div>
      {/each}
    </div>
  </div>
</section>

<footer class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-12">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="flex flex-col justify-between gap-8 md:flex-row md:items-start">
      <div class="max-w-[520px]">
        <div class="flex items-center gap-2.5">
          <BrandMark size={26} />
          <span class="text-sm font-semibold text-[var(--ink)]">MM3A Studio</span>
        </div>

        <p class="mt-3 text-xs leading-relaxed text-[var(--ink-secondary)]">
          {#if isZh}
            独立开源社区项目，非水月雨官方出品，与 MOONDROP 无隶属关系。仓库绝不分发任何官方专有固件二进制（*.fot / *.bin / *.elf），所有自定义固件均需用户本地提供经严格校验的官方基线镜像合成。
          {:else}
            Independent open-source community project, not an official MOONDROP product and not affiliated with MOONDROP. Proprietary firmware binaries (*.fot / *.bin / *.elf) are never redistributed; custom builds require a user-supplied, verified local baseline image.
          {/if}
        </p>
      </div>

      <div class="flex flex-wrap gap-x-6 gap-y-2.5 text-xs font-medium">
        <a
          href={REPO_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>GitHub</span>
          <ExternalLink size={12} aria-hidden="true" />
        </a>
        <a
          href={RELEASES_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>{isZh ? '最新发行版' : 'Latest Release'}</span>
          <ExternalLink size={12} aria-hidden="true" />
        </a>
        <a
          href={RELEASES_ALL_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>{isZh ? '升级与更新日志' : 'Upgrades & Changelog'}</span>
          <ExternalLink size={12} aria-hidden="true" />
        </a>
        <a
          href={DOCS_FEATURE_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>{isZh ? '产品功能树' : 'Feature Tree'}</span>
          <ExternalLink size={12} aria-hidden="true" />
        </a>
        <a
          href={DOCS_SPEC_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>{isZh ? '硬件协议规范' : 'Hardware Protocol Spec'}</span>
          <ExternalLink size={12} aria-hidden="true" />
        </a>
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
  .faq-chevron {
    transition: transform 200ms var(--ease-out);
  }
</style>
