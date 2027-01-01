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
  HOMEBREW_CASK_SNIPPET,
  HOMEBREW_CLI_SNIPPET,
  HOMEBREW_TAP_URL,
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
type CopyTarget = 'cli' | 'sha' | 'brew-cask' | 'brew-cli' | 'card-macos-brew' | 'card-cli-brew';

let manifest = $state<ReleaseManifestState>(createFallbackReleaseManifest());
let checkingRelease = $state(false);
let checkFeedback = $state<'idle' | 'hydrated' | 'fallback'>('idle');
let copiedBox = $state<CopyTarget | null>(null);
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

let activeShaSnippet = $derived(
  verifyShell === 'windows' ? SHA256_VERIFY_WIN_SNIPPET : SHA256_VERIFY_SNIPPET,
);
let activeCliInstallSnippet = $derived(pickText(CLI_INSTALL_SNIPPET, siteState.locale));

function matchesDownloadFilter(
  cardId: (typeof DOWNLOAD_CARDS)[number]['id'],
  filter: DownloadFilter,
): boolean {
  if (filter === 'all') return true;
  if (filter === 'desktop') return cardId === 'macos' || cardId === 'windows' || cardId === 'linux';
  if (filter === 'mobile') return cardId === 'android' || cardId === 'ios';
  return cardId === 'cli';
}

function formatAssetSummary(fileName: string, sizeBytes: number | null): string {
  const formattedSize = formatBytes(sizeBytes);
  return formattedSize ? `${fileName} ·\u00a0${formattedSize.replace(' ', '\u00a0')}` : fileName;
}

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

let downloadCardViews = $derived(
  DOWNLOAD_CARDS.map((card) => {
    const isMatched = matchesDownloadFilter(card.id, activeFilter);
    const isFocusedRing =
      activeFilter === 'all' ? isRecommendedCard(card.matchPlatforms) : isMatched;
    const asset = manifest.assets[card.assetSlot];
    const assetSummary = formatAssetSummary(asset.fileName, asset.sizeBytes);
    const brewCopyTarget: CopyTarget | null =
      card.id === 'macos' ? 'card-macos-brew' : card.id === 'cli' ? 'card-cli-brew' : null;
    return { card, isMatched, isFocusedRing, asset, assetSummary, brewCopyTarget };
  }),
);

async function copySnippet(content: string, box: CopyTarget) {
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
          <span class="stable-inline-stack justify-items-center">
            <span
              class="stable-stack-item whitespace-nowrap"
              data-active={checkingRelease ? 'true' : 'false'}
              aria-hidden={!checkingRelease ? 'true' : undefined}
            >
              {isZh ? '正在同步 Releases…' : 'Syncing Releases…'}
            </span>
            <span
              class="stable-stack-item whitespace-nowrap"
              data-active={!checkingRelease && Boolean(manifest.tagName) ? 'true' : 'false'}
              aria-hidden={checkingRelease || !manifest.tagName ? 'true' : undefined}
            >
              {isZh
                ? `已同步 ${manifest.tagName ?? 'v1.0.0'}`
                : `Synced ${manifest.tagName ?? 'v1.0.0'}`}
            </span>
            <span
              class="stable-stack-item whitespace-nowrap"
              data-active={!checkingRelease && !manifest.tagName ? 'true' : 'false'}
              aria-hidden={checkingRelease || Boolean(manifest.tagName) ? 'true' : undefined}
            >
              {isZh ? '同步最新版本号' : 'Check Latest Version'}
            </span>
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
            <span class="stable-inline-stack relative z-10 justify-items-center">
              <span class="stable-stack-item font-semibold" data-active="false" aria-hidden="true">
                {opt.label}
              </span>
              <span
                class={[
                  'stable-stack-item',
                  active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]',
                ]}
                data-active="true"
              >
                {opt.label}
              </span>
            </span>
          {/snippet}
        </SiteSpringSegment>

        <span class="stable-inline-stack font-metrology justify-items-center rounded-full bg-[var(--safe-soft)] px-2.5 py-0.5 font-semibold text-[var(--safe)]">
          <span class="stable-stack-item whitespace-nowrap" data-active="false" aria-hidden="true">
            GitHub Releases · Latest
          </span>
          <span class="stable-stack-item whitespace-nowrap" data-active="true">
            {manifest.tagName ? `GitHub Releases · ${manifest.tagName}` : 'GitHub Releases · Latest'}
          </span>
        </span>

        <span class="stable-stack text-[var(--ink-secondary)]">
          <span
            class="stable-stack-item"
            data-active={manifest.source === 'github-api' && Boolean(manifest.publishedAt) ? 'true' : 'false'}
            aria-hidden={!(manifest.source === 'github-api' && Boolean(manifest.publishedAt)) ? 'true' : undefined}
          >
            {isZh
              ? `已同步 API · 发布日期 ${manifest.publishedAt ?? '2026-01-01'}`
              : `Synced from API · Published ${manifest.publishedAt ?? '2026-01-01'}`}
          </span>
          <span
            class="stable-stack-item"
            data-active={!(manifest.source === 'github-api' && Boolean(manifest.publishedAt)) && checkFeedback === 'fallback' ? 'true' : 'false'}
            aria-hidden={!(!(manifest.source === 'github-api' && Boolean(manifest.publishedAt)) && checkFeedback === 'fallback') ? 'true' : undefined}
          >
            {isZh
              ? '当前网络受限未能读取最新版本信息，点击下方按钮仍可直接前往 GitHub 下载页'
              : 'Offline or unable to fetch latest metadata — buttons still link straight to GitHub Releases'}
          </span>
          <span
            class="stable-stack-item"
            data-active={!(manifest.source === 'github-api' && Boolean(manifest.publishedAt)) && checkFeedback !== 'fallback' ? 'true' : 'false'}
            aria-hidden={!(!(manifest.source === 'github-api' && Boolean(manifest.publishedAt)) && checkFeedback !== 'fallback') ? 'true' : undefined}
          >
            {#if isZh}
              应用内更新与离线安装统一指向 <a
                href={RELEASES_ALL_URL}
                target="_blank"
                rel="noopener noreferrer"
                tabindex={!(manifest.source === 'github-api' && Boolean(manifest.publishedAt)) && checkFeedback !== 'fallback' ? undefined : -1}
                class="font-medium text-[var(--accent)] no-underline underline-offset-4 hover:underline"
              >awsl1414/mm3a-studio Releases</a>
            {:else}
              In-app updates and installers pull from <a
                href={RELEASES_ALL_URL}
                target="_blank"
                rel="noopener noreferrer"
                tabindex={!(manifest.source === 'github-api' && Boolean(manifest.publishedAt)) && checkFeedback !== 'fallback' ? undefined : -1}
                class="font-medium text-[var(--accent)] no-underline underline-offset-4 hover:underline"
              >awsl1414/mm3a-studio Releases</a>
            {/if}
          </span>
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

    <!-- 6 张对称全平台下载卡（常驻等高网格 + 按平台平滑聚焦高亮，切换零坍塌跳变） -->
    <div class="mt-6 grid auto-rows-fr grid-cols-1 gap-5 md:grid-cols-2 lg:grid-cols-3">
      {#each downloadCardViews as { card, isMatched, isFocusedRing, asset, assetSummary, brewCopyTarget }, idx (card.id)}
        <article
          {@attach spotlightCard}
          {@attach scrollReveal({ delayMs: idx * 50 })}
          data-filter-match={isMatched ? 'true' : 'false'}
          class={[
            'site-card site-card-spotlight download-card flex flex-col justify-between p-6',
            isFocusedRing
              ? 'ring-2 ring-[var(--accent)] ring-offset-2 ring-offset-[var(--bg-subtle)]'
              : '',
            !isMatched ? 'download-card-dimmed' : '',
          ]}
        >
          <div>
            <div class="flex items-start justify-between gap-2">
              <div class="flex items-center gap-3">
                <span
                  class={[
                    'inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl',
                    isFocusedRing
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
                  {isZh ? '验证' : 'Status'}
                </dt>
                <dd
                  class={[
                    'm-0 text-right text-[11px] font-medium',
                    card.verificationTone === 'hardware'
                      ? 'text-[var(--safe)]'
                      : card.verificationTone === 'simulator'
                        ? 'text-[var(--accent)]'
                        : 'text-[var(--ink-secondary)]',
                  ]}
                >
                  {pickText(card.verificationStatus, siteState.locale)}
                </dd>
              </div>
              <div class="flex items-start justify-between gap-3">
                <dt class="shrink-0 pt-px text-[var(--ink-muted)]">
                  {isZh ? '资产' : 'Asset'}
                </dt>
                <dd
                  title={assetSummary}
                  class="font-metrology m-0 line-clamp-2 min-h-[2.75em] min-w-0 break-words text-right text-[11px] leading-snug text-[var(--ink-muted)]"
                >
                  {assetSummary}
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
                href={asset.downloadUrl}
                target="_blank"
                rel="noopener noreferrer"
                variant={isFocusedRing ? 'primary' : 'secondary'}
                size="card"
                iconMotion="download"
                className="min-w-0 flex-1 px-3 text-xs sm:text-[13px]"
              >
                <ArrowDownToLine size={14} aria-hidden="true" class="shrink-0" />
                <span>{pickText(card.actionLabel, siteState.locale)}</span>
              </SiteTactileButton>

              {#if card.brewCommand && brewCopyTarget}
                <SiteTactileButton
                  variant="outline"
                  size="card"
                  title={card.brewCommand}
                  ariaLabel={isZh ? `复制 Homebrew 命令：${card.brewCommand}` : `Copy Homebrew command: ${card.brewCommand}`}
                  onclick={() => {
                    if (card.brewCommand) {
                      copySnippet(card.brewCommand, brewCopyTarget);
                    }
                  }}
                  className="shrink-0 px-2.5 text-xs"
                >
                  <span class="stable-inline-stack justify-items-center">
                    <span
                      class="stable-stack-item inline-flex items-center gap-1.5"
                      data-active={copiedBox === brewCopyTarget ? 'true' : 'false'}
                      aria-hidden={copiedBox !== brewCopyTarget ? 'true' : undefined}
                    >
                      <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
                      <span>{isZh ? '已复制' : 'Copied'}</span>
                    </span>
                    <span
                      class="stable-stack-item inline-flex items-center gap-1.5"
                      data-active={copiedBox !== brewCopyTarget ? 'true' : 'false'}
                      aria-hidden={copiedBox === brewCopyTarget ? 'true' : undefined}
                    >
                      <Copy size={13} aria-hidden="true" />
                      <span class="font-metrology">brew</span>
                    </span>
                  </span>
                </SiteTactileButton>
              {:else if card.secondaryHref && card.secondaryLabel}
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

    <!-- Homebrew Tap 快捷安装条（零跳变宽锁复制按钮 + 对称双栏） -->
    <div
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 50 })}
      class="site-card site-card-spotlight mt-6 p-5 sm:p-6"
    >
      <div class="flex flex-col justify-between gap-2 sm:flex-row sm:items-center">
        <div class="flex flex-wrap items-center gap-2">
          <span class="inline-flex items-center gap-1.5 text-sm font-semibold text-[var(--ink)]">
            <Terminal size={16} aria-hidden="true" class="text-[var(--accent)]" />
            <span>{isZh ? 'Homebrew 快捷安装（社区 Tap）' : 'Install via Homebrew Tap'}</span>
          </span>
          <span
            class="font-metrology rounded-full bg-[var(--accent-soft)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--accent)]"
          >
            awsl1414/tap
          </span>
        </div>

        <a
          href={HOMEBREW_TAP_URL}
          target="_blank"
          rel="noopener noreferrer"
          class="font-metrology inline-flex shrink-0 items-center gap-1 text-xs text-[var(--accent)] no-underline hover:underline"
        >
          <span>awsl1414/homebrew-tap</span>
          <ArrowUpRight size={12} aria-hidden="true" />
        </a>
      </div>

      <p class="mt-2 text-xs leading-relaxed text-[var(--ink-secondary)]">
        {#if isZh}
          支持 macOS（Apple Silicon）桌面应用 Cask 与 macOS / Linux CLI &amp; 守护进程 Formula；Homebrew 5.x 首次安装第三方源需先执行一次
          <code class="font-metrology text-[var(--ink)]">brew trust awsl1414/tap</code>。
        {:else}
          Supports the macOS (Apple Silicon) desktop Cask and macOS / Linux CLI &amp; daemon Formula. On Homebrew 5.x, run
          <code class="font-metrology text-[var(--ink)]">brew trust awsl1414/tap</code>
          once before installing from a third-party tap.
        {/if}
      </p>

      <div class="mt-4 grid auto-rows-fr grid-cols-1 gap-3.5 lg:grid-cols-2">
        <div
          class="flex flex-col justify-between gap-2 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-3"
        >
          <div class="flex items-center justify-between gap-2 text-[11px] text-[var(--ink-muted)]">
            <span class="font-semibold text-[var(--ink)]">
              {isZh ? 'macOS 桌面应用（Apple Silicon）' : 'macOS Desktop App (Apple Silicon)'}
            </span>
            <span class="font-metrology shrink-0">Cask</span>
          </div>
          <div class="flex items-end justify-between gap-2.5">
            <div class="sha-code-scroll min-w-0 flex-1 overflow-x-auto">
              <pre class="font-metrology m-0 text-xs leading-relaxed text-[var(--ink)]"><code>{HOMEBREW_CASK_SNIPPET}</code></pre>
            </div>
            <SiteTactileButton
              variant="secondary"
              size="sm"
              ariaLabel={isZh ? '复制 macOS Homebrew Cask 安装命令' : 'Copy macOS Homebrew Cask command'}
              onclick={() => copySnippet(HOMEBREW_CASK_SNIPPET, 'brew-cask')}
              className="shrink-0"
            >
              <span class="stable-inline-stack justify-items-center">
                <span
                  class="stable-stack-item inline-flex items-center gap-1.5"
                  data-active={copiedBox === 'brew-cask' ? 'true' : 'false'}
                  aria-hidden={copiedBox !== 'brew-cask' ? 'true' : undefined}
                >
                  <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
                  <span>{isZh ? '已复制' : 'Copied'}</span>
                </span>
                <span
                  class="stable-stack-item inline-flex items-center gap-1.5"
                  data-active={copiedBox !== 'brew-cask' ? 'true' : 'false'}
                  aria-hidden={copiedBox === 'brew-cask' ? 'true' : undefined}
                >
                  <Copy size={13} aria-hidden="true" />
                  <span>{isZh ? '复制' : 'Copy'}</span>
                </span>
              </span>
            </SiteTactileButton>
          </div>
        </div>

        <div
          class="flex flex-col justify-between gap-2 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-3"
        >
          <div class="flex items-center justify-between gap-2 text-[11px] text-[var(--ink-muted)]">
            <span class="font-semibold text-[var(--ink)]">
              {isZh ? 'CLI & 守护进程（macOS / Linux）' : 'CLI & Daemon (macOS / Linux)'}
            </span>
            <span class="font-metrology shrink-0">Formula</span>
          </div>
          <div class="flex items-end justify-between gap-2.5">
            <div class="sha-code-scroll min-w-0 flex-1 overflow-x-auto">
              <pre class="font-metrology m-0 text-xs leading-relaxed text-[var(--ink)]"><code>{HOMEBREW_CLI_SNIPPET}</code></pre>
            </div>
            <SiteTactileButton
              variant="secondary"
              size="sm"
              ariaLabel={isZh ? '复制 CLI Homebrew Formula 安装命令' : 'Copy CLI Homebrew Formula command'}
              onclick={() => copySnippet(HOMEBREW_CLI_SNIPPET, 'brew-cli')}
              className="shrink-0"
            >
              <span class="stable-inline-stack justify-items-center">
                <span
                  class="stable-stack-item inline-flex items-center gap-1.5"
                  data-active={copiedBox === 'brew-cli' ? 'true' : 'false'}
                  aria-hidden={copiedBox !== 'brew-cli' ? 'true' : undefined}
                >
                  <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
                  <span>{isZh ? '已复制' : 'Copied'}</span>
                </span>
                <span
                  class="stable-stack-item inline-flex items-center gap-1.5"
                  data-active={copiedBox !== 'brew-cli' ? 'true' : 'false'}
                  aria-hidden={copiedBox === 'brew-cli' ? 'true' : undefined}
                >
                  <Copy size={13} aria-hidden="true" />
                  <span>{isZh ? '复制' : 'Copy'}</span>
                </span>
              </span>
            </SiteTactileButton>
          </div>
        </div>
      </div>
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
            <span class="stable-inline-stack justify-items-center">
              <span
                class="stable-stack-item inline-flex items-center gap-1.5"
                data-active={copiedBox === 'cli' ? 'true' : 'false'}
                aria-hidden={copiedBox !== 'cli' ? 'true' : undefined}
              >
                <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
                <span>{isZh ? '已复制' : 'Copied'}</span>
              </span>
              <span
                class="stable-stack-item inline-flex items-center gap-1.5"
                data-active={copiedBox !== 'cli' ? 'true' : 'false'}
                aria-hidden={copiedBox === 'cli' ? 'true' : undefined}
              >
                <Copy size={13} aria-hidden="true" />
                <span>{isZh ? '复制命令' : 'Copy'}</span>
              </span>
            </span>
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
                <span class="stable-inline-stack relative z-10 justify-items-center">
                  <span class="stable-stack-item font-semibold" data-active="false" aria-hidden="true">
                    {opt.label}
                  </span>
                  <span
                    class={['stable-stack-item', active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-muted)]']}
                    data-active="true"
                  >
                    {opt.label}
                  </span>
                </span>
              {/snippet}
            </SiteSpringSegment>
          </div>
          <p class="mt-2.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
            {#if isZh}
              每次发布均附带 <a
                href={manifest.assets.checksums.downloadUrl}
                target="_blank"
                rel="noopener noreferrer"
                class="font-metrology font-medium text-[var(--accent)] no-underline underline-offset-4 hover:underline"
              >{manifest.assets.checksums.fileName}</a> 完整性校验清单、公开可追溯的构建记录与完整更新说明；桌面端内置自动更新提醒，升级后自动保留您的本地调音库与偏好设置。
            {:else}
              Every GitHub Release includes <a
                href={manifest.assets.checksums.downloadUrl}
                target="_blank"
                rel="noopener noreferrer"
                class="font-metrology font-medium text-[var(--accent)] no-underline underline-offset-4 hover:underline"
              >{manifest.assets.checksums.fileName}</a> checksums, verifiable public build records, and clear release notes. Desktop apps include update checks and keep your local EQ library intact.
            {/if}
          </p>
        </div>

        <div
          class="mt-4 flex flex-col items-stretch gap-2.5 rounded-[var(--r-inner)] border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-2.5 sm:flex-row sm:items-center sm:justify-between sm:gap-2"
        >
          <div class="sha-code-scroll min-w-0 flex-1 overflow-x-auto">
            <div class="stable-stack">
              <code
                class="stable-stack-item font-metrology block whitespace-nowrap text-[11px] text-[var(--ink)] sm:text-xs"
                data-active={verifyShell === 'unix' ? 'true' : 'false'}
                aria-hidden={verifyShell !== 'unix' ? 'true' : undefined}
              >
                {SHA256_VERIFY_SNIPPET}
              </code>
              <code
                class="stable-stack-item font-metrology block whitespace-nowrap text-[11px] text-[var(--ink)] sm:text-xs"
                data-active={verifyShell === 'windows' ? 'true' : 'false'}
                aria-hidden={verifyShell !== 'windows' ? 'true' : undefined}
              >
                {SHA256_VERIFY_WIN_SNIPPET}
              </code>
            </div>
          </div>
          <SiteTactileButton
            variant="secondary"
            size="sm"
            onclick={() => copySnippet(activeShaSnippet, 'sha')}
            className="shrink-0 self-end sm:self-auto"
          >
            <span class="stable-inline-stack justify-items-center">
              <span
                class="stable-stack-item inline-flex items-center gap-1.5"
                data-active={copiedBox === 'sha' ? 'true' : 'false'}
                aria-hidden={copiedBox !== 'sha' ? 'true' : undefined}
              >
                <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
                <span>{isZh ? '已复制' : 'Copied'}</span>
              </span>
              <span
                class="stable-stack-item inline-flex items-center gap-1.5"
                data-active={copiedBox !== 'sha' ? 'true' : 'false'}
                aria-hidden={copiedBox === 'sha' ? 'true' : undefined}
              >
                <Copy size={13} aria-hidden="true" />
                <span>{isZh ? '复制' : 'Copy'}</span>
              </span>
            </span>
          </SiteTactileButton>
        </div>
      </div>
    </div>
  </div>
</section>

<style>
  .download-card {
    transition:
      opacity 220ms var(--ease-out),
      border-color 240ms var(--ease-out),
      box-shadow 260ms var(--ease-out);
  }

  .download-card-dimmed {
    opacity: 0.42;
  }

  .download-card-dimmed:hover,
  .download-card-dimmed:focus-within {
    opacity: 0.92;
  }

  .sha-code-scroll {
    scrollbar-width: none;
  }

  .sha-code-scroll::-webkit-scrollbar {
    display: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .download-card {
      transition-duration: 0.01ms;
    }
  }
</style>
