<script lang="ts">
import { ArrowUpRight, Check, ChevronDown, Copy, ShieldCheck } from '@lucide/svelte';
import {
  RELEASE_ASSET_CATALOG,
  SHA256_VERIFY_SNIPPET,
  SHA256_VERIFY_WIN_SNIPPET,
} from '../lib/download-catalog';
import { formatBytes, type ReleaseManifestState } from '../lib/release-manifest';
import { pickText } from '../lib/site-data';
import { scrollReveal } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';

interface Props {
  manifest: ReleaseManifestState;
}

let { manifest }: Props = $props();
let copiedKey = $state<'sha-unix' | 'sha-win' | null>(null);
let copyTimer = 0;
let isZh = $derived(siteState.locale === 'zh-CN');

$effect(() => {
  return () => {
    if (copyTimer !== 0) {
      window.clearTimeout(copyTimer);
      copyTimer = 0;
    }
  };
});
let isPreview = $derived(manifest.source === 'github-api' && manifest.channel === 'preview');
let summarySuffix = $derived.by(() => {
  if (!manifest.tagName) {
    return isZh ? '18 项' : '18 files';
  }
  const channelLabel = isPreview ? (isZh ? '预览版' : 'Preview') : isZh ? '稳定版' : 'Stable';
  return isZh
    ? `18 项 · ${channelLabel} ${manifest.tagName}`
    : `18 files · ${channelLabel} ${manifest.tagName}`;
});

let catalogRows = $derived(
  RELEASE_ASSET_CATALOG.map((row) => ({
    row,
    slot: manifest.assets[row.slotId],
  })),
);

async function copyCmd(content: string, key: 'sha-unix' | 'sha-win') {
  try {
    await navigator.clipboard.writeText(content);
    copiedKey = key;
    if (copyTimer !== 0) {
      window.clearTimeout(copyTimer);
    }
    copyTimer = window.setTimeout(() => {
      copyTimer = 0;
      if (copiedKey === key) {
        copiedKey = null;
      }
    }, 1800);
  } catch {
    // 忽略受限剪贴板
  }
}
</script>

<details
  class="release-details mt-5 rounded-[var(--r-card)] border border-[var(--border)] bg-[var(--surface)]"
  {@attach scrollReveal({ delayMs: 120 })}
>
  <summary
    class="pressable flex cursor-pointer list-none items-center justify-between gap-3 rounded-[calc(var(--r-card)-1px)] px-6 py-4 text-sm font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
  >
    <span class="inline-flex items-center gap-2">
      <ShieldCheck size={16} aria-hidden="true" class="text-[var(--safe)]" />
      <span>
        {isZh
          ? `SHA-256 校验命令与全部发行包直链总表（${summarySuffix}）`
          : `SHA-256 verification & full release asset table (${summarySuffix})`}
      </span>
    </span>
    <span class="release-chevron inline-flex shrink-0" aria-hidden="true">
      <ChevronDown size={16} />
    </span>
  </summary>

  <div class="space-y-6 border-t border-[var(--border-subtle)] px-6 py-5">
    <div class="flex flex-col justify-between gap-4 md:flex-row md:items-center">
      <div class="space-y-2 text-xs">
        <div class="flex flex-wrap items-center gap-2">
          <span class="font-semibold text-[var(--ink)]">
            {isZh ? '完整性校验清单' : 'Integrity Checksums'}
          </span>
          {#if isPreview && manifest.tagName}
            <span
              class="font-metrology rounded-full border border-[color-mix(in_srgb,var(--caution)_28%,transparent)] bg-[var(--caution-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--caution)]"
            >
              {isZh ? `预览版 · ${manifest.tagName}` : `Preview · ${manifest.tagName}`}
            </span>
          {/if}
          <a
            href={manifest.assets.checksums.downloadUrl}
            target="_blank"
            rel="noopener noreferrer"
            class="font-metrology inline-flex items-center gap-1 text-[var(--accent)] no-underline hover:underline"
          >
            <span>{manifest.assets.checksums.fileName}</span>
            <ArrowUpRight size={12} aria-hidden="true" />
          </a>
        </div>
        <p class="m-0 text-[var(--ink-muted)]">
          {isZh
            ? '预览版（vX.Y.Z-rc.N）与正式版（vX.Y.Z）享有同等完整的应用自升级签名、Android 发布签名、SHA-256 校验与 Sigstore 构建溯源证明。'
            : 'Preview (vX.Y.Z-rc.N) and stable (vX.Y.Z) releases carry identical app auto-update signing, Android release signing, SHA-256 checksums, and Sigstore build provenance.'}
        </p>
        <div class="flex flex-wrap items-center gap-3 text-[var(--ink-secondary)]">
          <button
            type="button"
            onclick={() => copyCmd(SHA256_VERIFY_SNIPPET, 'sha-unix')}
            aria-label={isZh
              ? '复制 macOS / Linux SHA-256 校验命令'
              : 'Copy macOS / Linux SHA-256 verification command'}
            title={isZh ? '点击复制命令' : 'Click to copy command'}
            class="pressable font-metrology inline-flex max-w-full items-center gap-1.5 rounded-[var(--r-control)] border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 py-1 text-left text-[11px] text-[var(--ink)]"
          >
            <span class="min-w-0 break-all">{SHA256_VERIFY_SNIPPET}</span>
            {#if copiedKey === 'sha-unix'}
              <Check size={12} aria-hidden="true" class="shrink-0 text-[var(--safe)]" />
            {:else}
              <Copy size={12} aria-hidden="true" class="shrink-0 text-[var(--ink-muted)]" />
            {/if}
          </button>
          <button
            type="button"
            onclick={() => copyCmd(SHA256_VERIFY_WIN_SNIPPET, 'sha-win')}
            aria-label={isZh
              ? '复制 Windows PowerShell SHA-256 校验命令'
              : 'Copy Windows PowerShell SHA-256 verification command'}
            title={isZh ? '点击复制命令' : 'Click to copy command'}
            class="pressable font-metrology inline-flex max-w-full items-center gap-1.5 rounded-[var(--r-control)] border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 py-1 text-left text-[11px] text-[var(--ink)]"
          >
            <span class="min-w-0 break-all">{SHA256_VERIFY_WIN_SNIPPET}</span>
            {#if copiedKey === 'sha-win'}
              <Check size={12} aria-hidden="true" class="shrink-0 text-[var(--safe)]" />
            {:else}
              <Copy size={12} aria-hidden="true" class="shrink-0 text-[var(--ink-muted)]" />
            {/if}
          </button>
          <span class="sr-only" aria-live="polite">
            {copiedKey ? (isZh ? '已复制 SHA-256 校验命令' : 'SHA-256 command copied') : ''}
          </span>
        </div>
      </div>

      <a
        href={manifest.releaseUrl}
        target="_blank"
        rel="noopener noreferrer"
        class="inline-flex shrink-0 items-center gap-1 text-xs font-medium text-[var(--accent)] no-underline hover:underline"
      >
        <span>{isZh ? '在 GitHub Releases 查看全部文件' : 'Open GitHub Releases'}</span>
        <ArrowUpRight size={13} aria-hidden="true" />
      </a>
    </div>

    <div class="overflow-x-auto">
      <table class="w-full min-w-[640px] border-collapse text-left text-xs">
        <thead>
          <tr class="border-b border-[var(--border)] text-[var(--ink-muted)]">
            <th scope="col" class="py-2 pr-3 font-medium">{isZh ? '平台' : 'Platform'}</th>
            <th scope="col" class="px-3 py-2 font-medium">{isZh ? '架构' : 'Arch'}</th>
            <th scope="col" class="px-3 py-2 font-medium">{isZh ? '格式' : 'Format'}</th>
            <th scope="col" class="px-3 py-2 font-medium">{isZh ? '文件名' : 'File'}</th>
            <th scope="col" class="py-2 pl-3 text-right font-medium">{isZh ? '下载' : 'Link'}</th>
          </tr>
        </thead>
        <tbody>
          {#each catalogRows as { row, slot } (row.slotId)}
            <tr class="border-b border-[var(--border-subtle)] last:border-b-0">
              <td class="py-2.5 pr-3 font-medium text-[var(--ink)]">
                {pickText(row.platform, siteState.locale)}
              </td>
              <td class="font-metrology px-3 py-2.5 text-[11px] text-[var(--ink-secondary)]">
                {row.arch}
              </td>
              <td class="px-3 py-2.5 text-[var(--ink-secondary)]">
                {pickText(row.format, siteState.locale)}
              </td>
              <td class="font-metrology px-3 py-2.5 text-[11px] text-[var(--ink-muted)]">
                {slot.fileName}
                {#if formatBytes(slot.sizeBytes)}
                  <span class="ml-1.5 text-[var(--ink-secondary)]">({formatBytes(slot.sizeBytes)})</span>
                {/if}
              </td>
              <td class="py-2.5 pl-3 text-right">
                <a
                  href={slot.downloadUrl}
                  target="_blank"
                  rel="noopener noreferrer"
                  class={[
                    'inline-flex items-center gap-1 font-medium no-underline hover:underline',
                    slot.available ? 'text-[var(--accent)]' : 'text-[var(--ink-secondary)]',
                  ]}
                >
                  <span>
                    {slot.available
                      ? isZh
                        ? '下载'
                        : 'Get'
                      : isZh
                        ? '查看发行页'
                        : 'View Release'}
                  </span>
                  <ArrowUpRight size={12} aria-hidden="true" />
                </a>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </div>
</details>

<style>
  .release-details summary::-webkit-details-marker {
    display: none;
  }

  .release-chevron {
    transition: transform 240ms var(--ease-out);
  }

  .release-details[open] .release-chevron {
    transform: rotate(180deg);
  }

  @media (prefers-reduced-motion: reduce) {
    .release-chevron {
      transition-duration: 0.01ms;
    }
  }
</style>
