<script lang="ts">
import { ArrowUpRight } from '@lucide/svelte';
import {
  DOCS_SPEC_URL,
  MOONDROP_HUB_URL,
  RELEASES_ALL_URL,
  RELEASES_URL,
  REPO_URL,
} from '../lib/site-data';
import { siteState } from '../lib/site-state.svelte';
import BrandMark from './BrandMark.svelte';

let isZh = $derived(siteState.locale === 'zh-CN');
</script>

<footer class="border-t border-[var(--border)] bg-[var(--bg)] py-10">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="flex flex-col justify-between gap-6 md:flex-row md:items-center">
      <div class="flex items-center gap-2.5">
        <BrandMark size={24} />
        <span class="text-sm font-semibold text-[var(--ink)]">MM3A Studio</span>
        <span class="font-metrology text-xs text-[var(--ink-muted)]">· MD-SP-007</span>
      </div>

      <div class="flex flex-wrap gap-x-5 gap-y-2 text-xs font-medium">
        <a href="./" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
          {isZh ? '返回首页' : 'Home'}
        </a>
        <a
          href="./#download"
          class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          {isZh ? '下载中心' : 'Downloads'}
        </a>
        <a href="./#faq" class="text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]">
          {isZh ? '常见问答' : 'FAQ'}
        </a>
        <a
          href={REPO_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>GitHub</span>
          <ArrowUpRight size={12} aria-hidden="true" />
        </a>
        <a
          href={RELEASES_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>{isZh ? '最新发行版' : 'Latest Release'}</span>
          <ArrowUpRight size={12} aria-hidden="true" />
        </a>
        <a
          href={RELEASES_ALL_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>{isZh ? '更新日志' : 'Changelog'}</span>
          <ArrowUpRight size={12} aria-hidden="true" />
        </a>
        <a
          href={DOCS_SPEC_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>{isZh ? '开发者技术文档' : 'Developer Specs'}</span>
          <ArrowUpRight size={12} aria-hidden="true" />
        </a>
        <a
          href={MOONDROP_HUB_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="inline-flex items-center gap-1 text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
        >
          <span>{isZh ? '水月雨社区' : 'MOONDROP Hub'}</span>
          <ArrowUpRight size={12} aria-hidden="true" />
        </a>
      </div>
    </div>

    <p class="mt-5 mb-0 text-xs leading-relaxed text-[var(--ink-muted)]">
      {#if isZh}
        独立开源社区项目，与水月雨（MOONDROP）官方无隶属或背书关系，所有产品名与商标归各自权利人所有。仓库与安装包不内置官方专有固件二进制；应用内支持一键匿名从官方源获取并校验 1.2.5 基线后本地合成，也保留本地离线导入。
      {:else}
        Independent open-source community project, not affiliated with or endorsed by MOONDROP. All product names and trademarks belong to their respective owners. Proprietary firmware binaries are never bundled; the app anonymously fetches and verifies the official 1.2.5 baseline locally with offline import kept as fallback.
      {/if}
    </p>
  </div>
</footer>
