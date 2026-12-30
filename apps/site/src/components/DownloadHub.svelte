<script lang="ts">
import {
  ArrowDownToLine,
  Check,
  Copy,
  ExternalLink,
  Laptop,
  Monitor,
  RefreshCw,
  ShieldCheck,
  Smartphone,
  Terminal,
} from '@lucide/svelte';
import {
  createFallbackReleaseManifest,
  fetchLatestReleaseManifest,
  formatBytes,
  type ReleaseManifestState,
} from '../lib/release-manifest';
import {
  CLI_INSTALL_SNIPPET,
  DOWNLOAD_CARDS,
  pickText,
  RELEASES_ALL_URL,
  SHA256_VERIFY_SNIPPET,
} from '../lib/site-data';
import { siteState, type VisitorPlatform } from '../lib/site-state.svelte';

let manifest = $state<ReleaseManifestState>(createFallbackReleaseManifest());
let checkingRelease = $state(false);
let checkFeedback = $state<'idle' | 'hydrated' | 'fallback'>('idle');
let copiedBox = $state<'cli' | 'sha' | null>(null);
let isZh = $derived(siteState.locale === 'zh-CN');

const platformNames: Record<VisitorPlatform, { zh: string; en: string }> = {
  macos: { zh: 'macOS', en: 'macOS' },
  windows: { zh: 'Windows', en: 'Windows' },
  linux: { zh: 'Linux', en: 'Linux' },
  android: { zh: 'Android', en: 'Android' },
  ios: { zh: 'iOS', en: 'iOS' },
};

async function refreshFromGithubReleases() {
  if (checkingRelease) {
    return;
  }
  checkingRelease = true;
  const hydrated = await fetchLatestReleaseManifest();
  checkingRelease = false;
  if (hydrated) {
    manifest = hydrated;
    checkFeedback = 'hydrated';
  } else {
    checkFeedback = 'fallback';
  }
}

async function copySnippet(content: string, box: 'cli' | 'sha') {
  try {
    await navigator.clipboard.writeText(content);
    copiedBox = box;
    window.setTimeout(() => {
      if (copiedBox === box) {
        copiedBox = null;
      }
    }, 1800);
  } catch {
    // 忽略受限剪贴板
  }
}
</script>

<section id="download" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-16 sm:py-24">
  <div class="mx-auto max-w-[1200px] px-4 sm:px-6 lg:px-8">
    <div class="flex flex-col justify-between gap-4 lg:flex-row lg:items-end">
      <div class="max-w-[680px]">
        <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
          {isZh ? '全平台下载与版本升级（GitHub Releases）' : 'Download & Upgrade via GitHub Releases'}
        </h2>
        <p class="mt-3 text-base text-[var(--ink-secondary)]">
          {#if isZh}
            全平台安装包、CLI 二进制与后续应用更新日志统一通过 GitHub Releases 分发并附带 SHA-256 摘要；已检测到当前系统为
            <strong class="font-semibold text-[var(--ink)]">
              {platformNames[siteState.visitorPlatform].zh}
            </strong>
            ，推荐项已高亮。
          {:else}
            Installers, CLI binaries, app upgrades, and changelogs are distributed transparently via GitHub Releases with SHA-256 digests. Detected
            <strong class="font-semibold text-[var(--ink)]">
              {platformNames[siteState.visitorPlatform].en}
            </strong>
            — your recommended download is highlighted.
          {/if}
        </p>
      </div>

      <div class="flex flex-wrap items-center gap-2.5">
        <button
          type="button"
          onclick={refreshFromGithubReleases}
          disabled={checkingRelease}
          class="btn-secondary text-xs sm:text-sm"
        >
          <RefreshCw
            size={15}
            aria-hidden="true"
            class={checkingRelease ? 'animate-spin' : ''}
          />
          <span>
            {#if checkingRelease}
              {isZh ? '正在同步 Releases…' : 'Syncing Releases…'}
            {:else if manifest.tagName}
              {isZh ? `已同步 ${manifest.tagName}` : `Synced ${manifest.tagName}`}
            {:else}
              {isZh ? '同步最新版本号' : 'Check Latest Version'}
            {/if}
          </span>
        </button>

        <a
          href={RELEASES_ALL_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="btn-secondary text-xs sm:text-sm"
        >
          <span>{isZh ? '更新日志与历史版本' : 'Changelog & Upgrades'}</span>
          <ExternalLink size={15} aria-hidden="true" />
        </a>
      </div>
    </div>

    <!-- 版本通道状态条（静态占位 + 可选 API 水合） -->
    <div
      class="mt-6 flex flex-wrap items-center justify-between gap-3 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface)] px-4 py-3 text-xs"
    >
      <div class="flex flex-wrap items-center gap-2.5">
        <span class="font-metrology rounded-full bg-[var(--safe-soft)] px-2.5 py-0.5 font-semibold text-[var(--safe)]">
          {manifest.tagName ?? (isZh ? 'GitHub Releases · Latest' : 'GitHub Releases · Latest')}
        </span>
        <span class="text-[var(--ink-secondary)]">
          {#if manifest.source === 'github-api' && manifest.publishedAt}
            {isZh
              ? `已连接 GitHub Releases API · 发布日期 ${manifest.publishedAt}`
              : `Synced from GitHub Releases API · Published ${manifest.publishedAt}`}
          {:else if checkFeedback === 'fallback'}
            {isZh
              ? '当前仓库尚未发布正式 Tag 或网络受限，已保持 GitHub Releases 最新入口与标准资产清单'
              : 'No published tag returned or offline — using canonical GitHub Releases links and manifest'}
          {:else}
            {isZh
              ? '应用内更新与离线安装统一指向 awsl1414/mm3a-studio Releases 通道'
              : 'In-app updates and standalone installers pull from awsl1414/mm3a-studio Releases'}
          {/if}
        </span>
      </div>
      <a
        href={manifest.assets.checksums.downloadUrl}
        target="_blank"
        rel="noopener noreferrer"
        class="font-metrology inline-flex items-center gap-1 text-[var(--accent)] no-underline hover:underline"
      >
        <span>{manifest.assets.checksums.fileName}</span>
        <ExternalLink size={12} aria-hidden="true" />
      </a>
    </div>

    <!-- 6 张对称全平台下载卡（macOS / Windows / Linux / Android / iOS / CLI） -->
    <div class="mt-6 grid grid-cols-1 gap-5 md:grid-cols-2 lg:grid-cols-3">
      {#each DOWNLOAD_CARDS as card (card.id)}
        <article
          class={[
            'site-card flex flex-col justify-between p-6',
            card.matchPlatforms.includes(siteState.visitorPlatform)
              ? 'ring-2 ring-[var(--accent)] ring-offset-2 ring-offset-[var(--bg-subtle)]'
              : '',
          ]}
        >
          <div>
            <div class="flex items-start justify-between gap-2">
              <div class="flex items-center gap-3">
                <span
                  class={[
                    'inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl',
                    card.matchPlatforms.includes(siteState.visitorPlatform)
                      ? 'bg-[var(--accent)] text-[var(--on-accent)]'
                      : 'bg-[var(--bg-subtle)] text-[var(--ink)]',
                  ]}
                >
                  {#if card.id === 'macos'}
                    <Laptop size={19} aria-hidden="true" />
                  {:else if card.id === 'android' || card.id === 'ios'}
                    <Smartphone size={19} aria-hidden="true" />
                  {:else if card.id === 'cli'}
                    <Terminal size={19} aria-hidden="true" />
                  {:else}
                    <Monitor size={19} aria-hidden="true" />
                  {/if}
                </span>
                <div>
                  <h3 class="text-base font-bold text-[var(--ink)]">
                    {pickText(card.name, siteState.locale)}
                  </h3>
                  <div class="font-metrology text-[11px] text-[var(--ink-secondary)]">
                    {pickText(card.format, siteState.locale)}
                  </div>
                </div>
              </div>

              {#if card.matchPlatforms.includes(siteState.visitorPlatform)}
                <span
                  class="shrink-0 rounded-full bg-[var(--accent-soft)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--accent)]"
                >
                  {isZh ? '当前推荐' : 'Detected'}
                </span>
              {/if}
            </div>

            <dl class="mt-4 space-y-2 border-t border-[var(--border-subtle)] pt-3.5 text-xs">
              <div class="flex items-baseline justify-between gap-3">
                <dt class="shrink-0 text-[var(--ink-muted)]">
                  {isZh ? '系统' : 'OS'}
                </dt>
                <dd class="m-0 text-right font-medium text-[var(--ink)]">
                  {pickText(card.requirements, siteState.locale)}
                </dd>
              </div>
              <div class="flex items-baseline justify-between gap-3">
                <dt class="shrink-0 text-[var(--ink-muted)]">
                  {isZh ? '通道' : 'Link'}
                </dt>
                <dd class="font-metrology m-0 text-right text-[11px] text-[var(--ink-secondary)]">
                  {pickText(card.transport, siteState.locale)}
                </dd>
              </div>
              <div class="flex items-baseline justify-between gap-3">
                <dt class="shrink-0 text-[var(--ink-muted)]">
                  {isZh ? '资产' : 'Asset'}
                </dt>
                <dd class="font-metrology m-0 truncate text-right text-[11px] text-[var(--ink-muted)]">
                  {manifest.assets[card.assetSlot].fileName}
                  {#if formatBytes(manifest.assets[card.assetSlot].sizeBytes)}
                    · {formatBytes(manifest.assets[card.assetSlot].sizeBytes)}
                  {/if}
                </dd>
              </div>
            </dl>
          </div>

          <div class="mt-5 space-y-2.5 pt-1">
            <p class="m-0 text-xs text-[var(--ink-muted)]">
              {pickText(card.secondaryNote, siteState.locale)}
            </p>
            <div class="flex items-center gap-2">
              <a
                href={manifest.assets[card.assetSlot].downloadUrl}
                target="_blank"
                rel="noopener noreferrer"
                class={[
                  card.matchPlatforms.includes(siteState.visitorPlatform)
                    ? 'btn-primary'
                    : 'btn-secondary',
                  'flex-1 whitespace-nowrap px-3.5 text-xs sm:text-sm',
                ]}
              >
                <ArrowDownToLine size={15} aria-hidden="true" class="shrink-0" />
                <span>{pickText(card.actionLabel, siteState.locale)}</span>
              </a>
              {#if card.secondaryHref && card.secondaryLabel}
                <a
                  href={card.secondaryHref}
                  target="_blank"
                  rel="noopener noreferrer"
                  class="pressable inline-flex min-h-[46px] shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-[var(--border)] px-3 text-xs font-medium text-[var(--ink-secondary)] no-underline hover:text-[var(--ink)]"
                >
                  <span>{pickText(card.secondaryLabel, siteState.locale)}</span>
                  <ExternalLink size={12} aria-hidden="true" />
                </a>
              {/if}
            </div>
          </div>
        </article>
      {/each}
    </div>

    <!-- CLI 源码安装 & SHA-256 完整性校验条 -->
    <div class="mt-6 grid grid-cols-1 gap-5 lg:grid-cols-12">
      <div
        class="overflow-hidden rounded-[var(--r-card)] border border-[var(--border)] bg-[var(--surface-code)] text-[var(--ink-code)] lg:col-span-7"
      >
        <div class="flex items-center justify-between border-b border-white/10 px-5 py-3">
          <div class="flex items-center gap-2 text-xs font-medium text-slate-200">
            <Terminal size={14} aria-hidden="true" class="text-amber-400" />
            <span>
              {isZh ? '源码构建 CLI & Linux udev 授权' : 'Install CLI from Source & Linux udev'}
            </span>
          </div>
          <button
            type="button"
            onclick={() => copySnippet(CLI_INSTALL_SNIPPET, 'cli')}
            class="pressable inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/5 px-2.5 py-1 text-xs text-slate-200 hover:bg-white/10"
          >
            {#if copiedBox === 'cli'}
              <Check size={13} aria-hidden="true" />
              <span>{isZh ? '已复制' : 'Copied'}</span>
            {:else}
              <Copy size={13} aria-hidden="true" />
              <span>{isZh ? '复制命令' : 'Copy'}</span>
            {/if}
          </button>
        </div>
        <pre class="font-metrology m-0 overflow-x-auto p-5 text-xs leading-relaxed text-slate-200"><code>{CLI_INSTALL_SNIPPET}</code></pre>
      </div>

      <div class="site-card flex flex-col justify-between p-6 lg:col-span-5">
        <div>
          <div class="flex items-center gap-2 text-sm font-semibold text-[var(--ink)]">
            <ShieldCheck size={18} aria-hidden="true" class="text-[var(--safe)]" />
            <span>{isZh ? '下载校验与升级说明（SHA-256）' : 'SHA-256 Verification & Upgrades'}</span>
          </div>
          <p class="mt-2 text-xs leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              每次 GitHub Release 均附带 SHA256SUMS.txt 校验清单与完整变更日志。桌面与移动端升级只需覆盖安装对应平台最新发行包，本地 SQLite 调音库与偏好自动保留。
            {:else}
              Every GitHub Release publishes SHA256SUMS.txt and a full changelog. Upgrading desktop or mobile preserves your local SQLite EQ library and settings seamlessly.
            {/if}
          </p>
        </div>

        <div
          class="mt-4 flex items-center justify-between gap-2 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5"
        >
          <code class="font-metrology truncate text-xs text-[var(--ink)]">
            shasum -a 256 MM3A-Studio-*.dmg
          </code>
          <button
            type="button"
            onclick={() => copySnippet(SHA256_VERIFY_SNIPPET, 'sha')}
            class="pressable inline-flex shrink-0 items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-xs font-medium text-[var(--ink)]"
          >
            {#if copiedBox === 'sha'}
              <Check size={13} aria-hidden="true" />
              <span>{isZh ? '已复制' : 'Copied'}</span>
            {:else}
              <Copy size={13} aria-hidden="true" />
              <span>{isZh ? '复制' : 'Copy'}</span>
            {/if}
          </button>
        </div>
      </div>
    </div>
  </div>
</section>
