<script lang="ts">
import {
  ArrowDownToLine,
  ArrowUpRight,
  Check,
  Copy,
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
  SHA256_VERIFY_WIN_SNIPPET,
} from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState, type VisitorPlatform } from '../lib/site-state.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

type DownloadFilter = 'all' | 'desktop' | 'mobile' | 'cli';
type VerifyShell = 'unix' | 'windows';

let manifest = $state<ReleaseManifestState>(createFallbackReleaseManifest());
let checkingRelease = $state(false);
let checkFeedback = $state<'idle' | 'hydrated' | 'fallback'>('idle');
let copiedBox = $state<'cli' | 'sha' | null>(null);
let activeFilter = $state<DownloadFilter>('all');
let verifyShell = $state<VerifyShell>(siteState.visitorPlatform === 'windows' ? 'windows' : 'unix');

let isZh = $derived(siteState.locale === 'zh-CN');

const platformNames: Record<VisitorPlatform, { zh: string; en: string }> = {
  macos: { zh: 'macOS', en: 'macOS' },
  windows: { zh: 'Windows', en: 'Windows' },
  linux: { zh: 'Linux', en: 'Linux' },
  android: { zh: 'Android', en: 'Android' },
  ios: { zh: 'iOS', en: 'iOS' },
};

let filterOptions = $derived<readonly SpringSegmentOption<DownloadFilter>[]>([
  { value: 'all', label: isZh ? '全部平台 (6)' : 'All (6)' },
  { value: 'desktop', label: isZh ? '桌面端' : 'Desktop' },
  { value: 'mobile', label: isZh ? '移动端' : 'Mobile' },
  { value: 'cli', label: isZh ? 'CLI 工具' : 'CLI' },
]);

let verifyShellOptions = $derived<readonly SpringSegmentOption<VerifyShell>[]>([
  { value: 'unix', label: 'macOS / Linux' },
  { value: 'windows', label: 'Windows' },
]);

let filteredCards = $derived.by(() => {
  if (activeFilter === 'all') return DOWNLOAD_CARDS;
  if (activeFilter === 'desktop') {
    return DOWNLOAD_CARDS.filter((c) => c.id === 'macos' || c.id === 'windows' || c.id === 'linux');
  }
  if (activeFilter === 'mobile') {
    return DOWNLOAD_CARDS.filter((c) => c.id === 'android' || c.id === 'ios');
  }
  return DOWNLOAD_CARDS.filter((c) => c.id === 'cli');
});

let activeShaSnippet = $derived(
  verifyShell === 'windows' ? SHA256_VERIFY_WIN_SNIPPET : SHA256_VERIFY_SNIPPET,
);
let activeCliInstallSnippet = $derived(pickText(CLI_INSTALL_SNIPPET, siteState.locale));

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

function isRecommendedCard(matchPlatforms: readonly VisitorPlatform[]): boolean {
  return matchPlatforms.includes(siteState.visitorPlatform);
}

function splitAssetTokens(fileName: string): string[] {
  return fileName
    .split(' / ')
    .map((part) => part.trim())
    .filter((part) => part.length > 0);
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
    <div
      class="flex flex-col justify-between gap-4 lg:flex-row lg:items-end"
      {@attach scrollReveal({ delayMs: 0 })}
    >
      <div class="max-w-[580px]">
        <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.15rem]">
          {isZh ? '全平台下载与版本升级（GitHub Releases）' : 'Download & Upgrade via GitHub Releases'}
        </h2>
        <p class="mt-3 text-base text-[var(--ink-secondary)]">
          {#if isZh}
            全平台安装包、CLI 二进制与后续应用更新日志统一通过 GitHub Releases 分发并附带
            <span class="whitespace-nowrap">SHA-256</span>
            摘要；已检测到当前系统为
            <strong class="font-semibold text-[var(--ink)]">
              {platformNames[siteState.visitorPlatform].zh}
            </strong>
            ，推荐项已高亮。
          {:else}
            Installers, CLI binaries, app upgrades, and changelogs are distributed transparently via GitHub Releases with
            <span class="whitespace-nowrap">SHA-256</span>
            digests. Detected
            <strong class="font-semibold text-[var(--ink)]">
              {platformNames[siteState.visitorPlatform].en}
            </strong>
            — your recommended download is highlighted.
          {/if}
        </p>
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-2.5">
        <SiteTactileButton
          variant="secondary"
          size="md"
          disabled={checkingRelease}
          onclick={refreshFromGithubReleases}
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
        </SiteTactileButton>

        <SiteTactileButton
          href={RELEASES_ALL_URL}
          target="_blank"
          rel="noopener noreferrer"
          variant="secondary"
          size="md"
          iconMotion="external"
        >
          <span>{isZh ? '更新日志与历史版本' : 'Changelog & Upgrades'}</span>
          <ArrowUpRight size={15} aria-hidden="true" />
        </SiteTactileButton>
      </div>
    </div>

    <!-- 平台筛选弹性滑块 + 版本通道状态条 -->
    <div
      class="mt-6 flex flex-col justify-between gap-3 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--surface)] px-4 py-3 text-xs lg:flex-row lg:items-center"
      {@attach scrollReveal({ delayMs: 40 })}
    >
      <div class="flex flex-wrap items-center gap-2.5">
        <SiteSpringSegment
          options={filterOptions}
          value={activeFilter}
          onchange={(next) => (activeFilter = next)}
          role="tablist"
          variant="glass"
          layout="row"
          ariaLabel={isZh ? '按平台筛选安装包' : 'Filter downloads by platform'}
          containerClass="rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] p-0.5 gap-0.5"
          itemClass="whitespace-nowrap rounded-full px-3 py-1 text-xs font-medium"
        >
          {#snippet item(opt, active)}
            <span
              class={[
                'relative z-10',
                active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]',
              ]}
            >
              {opt.label}
            </span>
          {/snippet}
        </SiteSpringSegment>

        <span class="font-metrology rounded-full bg-[var(--safe-soft)] px-2.5 py-0.5 font-semibold text-[var(--safe)]">
          {manifest.tagName ?? 'GitHub Releases · Latest'}
        </span>

        <span class="text-[var(--ink-secondary)]">
          {#if manifest.source === 'github-api' && manifest.publishedAt}
            {isZh
              ? `已同步 API · 发布日期 ${manifest.publishedAt}`
              : `Synced from API · Published ${manifest.publishedAt}`}
          {:else if checkFeedback === 'fallback'}
            {isZh
              ? '当前尚未发布正式 Tag 或网络受限，已保留标准 GitHub Releases 资产入口'
              : 'No published tag returned or offline — using canonical GitHub Releases links'}
          {:else}
            {isZh
              ? '应用内更新与离线安装统一指向 awsl1414/mm3a-studio Releases'
              : 'In-app updates and installers pull from awsl1414/mm3a-studio Releases'}
          {/if}
        </span>
      </div>

      <a
        href={manifest.assets.checksums.downloadUrl}
        target="_blank"
        rel="noopener noreferrer"
        class="font-metrology inline-flex shrink-0 items-center gap-1 text-[var(--accent)] no-underline hover:underline"
      >
        <span>{manifest.assets.checksums.fileName}</span>
        <ArrowUpRight size={12} aria-hidden="true" />
      </a>
    </div>

    <!-- 6 张对称全平台下载卡（macOS / Windows / Linux / Android / iOS / CLI） -->
    <div class="mt-6 grid grid-cols-1 gap-5 md:grid-cols-2 lg:grid-cols-3">
      {#each filteredCards as card, idx (card.id)}
        <article
          {@attach spotlightCard}
          {@attach scrollReveal({ delayMs: idx * 50 })}
          class={[
            'site-card site-card-spotlight panel-cross-enter flex flex-col justify-between p-6',
            isRecommendedCard(card.matchPlatforms)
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
                    isRecommendedCard(card.matchPlatforms)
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

              {#if isRecommendedCard(card.matchPlatforms)}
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
                <dd class="font-metrology m-0 flex min-w-0 flex-wrap justify-end gap-x-1 text-right text-[11px] leading-snug text-[var(--ink-muted)]">
                  {#each splitAssetTokens(manifest.assets[card.assetSlot].fileName) as token, idx (`${idx}-${token}`)}
                    <span class={idx > 0 ? 'whitespace-nowrap' : 'max-w-full break-words'}>
                      {#if idx > 0}
                        <span aria-hidden="true">{'/\u00a0'}</span>
                      {/if}{token}
                    </span>
                  {/each}
                  {#if formatBytes(manifest.assets[card.assetSlot].sizeBytes)}
                    <span class="whitespace-nowrap">
                      · {formatBytes(manifest.assets[card.assetSlot].sizeBytes)}
                    </span>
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
              <SiteTactileButton
                href={manifest.assets[card.assetSlot].downloadUrl}
                target="_blank"
                rel="noopener noreferrer"
                variant={isRecommendedCard(card.matchPlatforms) ? 'primary' : 'secondary'}
                size="card"
                iconMotion="download"
                className="min-w-0 flex-1 px-3 text-xs sm:text-[13px]"
              >
                <ArrowDownToLine size={14} aria-hidden="true" class="shrink-0" />
                <span>{pickText(card.actionLabel, siteState.locale)}</span>
              </SiteTactileButton>

              {#if card.secondaryHref && card.secondaryLabel}
                <SiteTactileButton
                  href={card.secondaryHref}
                  target="_blank"
                  rel="noopener noreferrer"
                  variant="outline"
                  size="card"
                  iconMotion="external"
                  className="shrink-0 px-3 text-xs"
                >
                  <span>{pickText(card.secondaryLabel, siteState.locale)}</span>
                  <ArrowUpRight size={13} aria-hidden="true" />
                </SiteTactileButton>
              {/if}
            </div>
          </div>
        </article>
      {/each}
    </div>

    <!-- CLI 源码安装 & SHA-256 完整性校验条 -->
    <div class="mt-6 grid grid-cols-1 gap-5 lg:grid-cols-12">
      <div
        {@attach scrollReveal({ delayMs: 60 })}
        class="overflow-hidden rounded-[var(--r-card)] border border-[var(--border)] bg-[var(--surface-code)] text-[var(--ink-code)] lg:col-span-7"
      >
        <div class="flex items-center justify-between border-b border-white/10 px-5 py-3">
          <div class="flex items-center gap-2 text-xs font-medium text-slate-200">
            <Terminal size={14} aria-hidden="true" class="text-amber-400" />
            <span>
              {isZh ? '源码构建 CLI & Linux udev 授权' : 'Install CLI from Source & Linux udev'}
            </span>
          </div>
          <SiteTactileButton
            variant="code"
            size="sm"
            onclick={() => copySnippet(activeCliInstallSnippet, 'cli')}
          >
            {#if copiedBox === 'cli'}
              <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
              <span>{isZh ? '已复制' : 'Copied'}</span>
            {:else}
              <Copy size={13} aria-hidden="true" />
              <span>{isZh ? '复制命令' : 'Copy'}</span>
            {/if}
          </SiteTactileButton>
        </div>
        <pre class="font-metrology m-0 overflow-x-auto p-5 text-xs leading-relaxed text-slate-200"><code>{activeCliInstallSnippet}</code></pre>
      </div>

      <div
        {@attach spotlightCard}
        {@attach scrollReveal({ delayMs: 120 })}
        class="site-card site-card-spotlight flex flex-col justify-between p-6 lg:col-span-5"
      >
        <div>
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2 text-sm font-semibold text-[var(--ink)]">
              <ShieldCheck size={18} aria-hidden="true" class="text-[var(--safe)]" />
              <span>{isZh ? '下载校验与升级（SHA-256）' : 'SHA-256 Verification'}</span>
            </div>
            <SiteSpringSegment
              options={verifyShellOptions}
              value={verifyShell}
              onchange={(next) => (verifyShell = next)}
              role="group"
              variant="compact"
              layout="row"
              ariaLabel={isZh ? '校验命令平台切换' : 'Checksum command platform'}
              containerClass="rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] p-0.5"
              itemClass="whitespace-nowrap rounded-full px-2.5 py-0.5 text-[11px] font-medium"
            >
              {#snippet item(opt, active)}
                <span class={['relative z-10', active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-muted)]']}>
                  {opt.label}
                </span>
              {/snippet}
            </SiteSpringSegment>
          </div>
          <p class="mt-2.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              每次 GitHub Release 均附带 SHA256SUMS.txt 校验清单与完整变更日志。桌面与移动端升级只需覆盖安装对应平台最新发行包，离线本地调音库与偏好设置自动保留。
            {:else}
              Every GitHub Release publishes SHA256SUMS.txt and a full changelog. Upgrading desktop or mobile preserves your offline local EQ library and settings seamlessly.
            {/if}
          </p>
        </div>

        <div
          class="mt-4 flex flex-col items-stretch gap-2.5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5 sm:flex-row sm:items-center sm:justify-between sm:gap-2"
        >
          <div class="min-w-0 flex-1 overflow-x-auto">
            <code
              class="font-metrology block whitespace-nowrap text-[11px] text-[var(--ink)] sm:text-xs"
            >
              {activeShaSnippet}
            </code>
          </div>
          <SiteTactileButton
            variant="secondary"
            size="sm"
            onclick={() => copySnippet(activeShaSnippet, 'sha')}
            className="shrink-0 self-end sm:self-auto"
          >
            {#if copiedBox === 'sha'}
              <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
              <span>{isZh ? '已复制' : 'Copied'}</span>
            {:else}
              <Copy size={13} aria-hidden="true" />
              <span>{isZh ? '复制' : 'Copy'}</span>
            {/if}
          </SiteTactileButton>
        </div>
      </div>
    </div>
  </div>
</section>
