<script lang="ts">
import {
  AlertTriangle,
  ArrowDownToLine,
  ArrowUpRight,
  Check,
  Copy,
  Cpu,
  RefreshCw,
} from '@lucide/svelte';
import {
  HOMEBREW_CASK_SNIPPET,
  isIntelMacVisitor,
  PACKAGING_GUIDE_URL,
} from '../lib/download-catalog';
import { fetchDualChannelReleasesWithStatus } from '../lib/release-fetch';
import {
  createFallbackDualChannelState,
  type DualChannelReleaseState,
  formatBytes,
  getActiveReleaseManifest,
  type ReleaseChannel,
  resolveRecommendedSlotId,
} from '../lib/release-manifest';
import { RELEASES_ALL_URL } from '../lib/site-data';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState } from '../lib/site-state.svelte';
import DownloadManifestDetails from './DownloadManifestDetails.svelte';
import DownloadOsWorkbench from './DownloadOsWorkbench.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

let dualState = $state<DualChannelReleaseState>(createFallbackDualChannelState());
let activeChannel = $state<ReleaseChannel>('stable');
let checkingRelease = $state(false);
let checkFeedback = $state<'idle' | 'hydrated' | 'fallback' | 'rate-limited'>('idle');
let copiedHeroBrew = $state(false);

let manualRefreshController: AbortController | null = null;
let copyBrewTimer = 0;

let isZh = $derived(siteState.locale === 'zh-CN');
let isIntelMac = $derived(isIntelMacVisitor(siteState.visitorPlatform, siteState.visitorArch));
let manifest = $derived(getActiveReleaseManifest(dualState, activeChannel));
let isPreviewChannel = $derived(manifest.source === 'github-api' && manifest.channel === 'preview');

let channelOptions = $derived<readonly SpringSegmentOption<ReleaseChannel>[]>([
  { value: 'stable', label: isZh ? '稳定版' : 'Stable' },
  { value: 'preview', label: isZh ? '预览版' : 'Preview' },
]);

let previewBadgeText = $derived(
  manifest.tagName
    ? isZh
      ? `预览版 · ${manifest.tagName}`
      : `Preview · ${manifest.tagName}`
    : isZh
      ? '预览版'
      : 'Preview',
);

$effect(() => {
  const controller = new AbortController();
  void (async () => {
    const result = await fetchDualChannelReleasesWithStatus({ signal: controller.signal });
    if (controller.signal.aborted || result.status === 'aborted') {
      return;
    }
    if (result.state) {
      dualState = result.state;
      activeChannel = result.state.defaultChannel;
      checkFeedback = 'hydrated';
    } else {
      checkFeedback = result.status === 'rate-limited' ? 'rate-limited' : 'fallback';
    }
  })();
  return () => {
    controller.abort();
    manualRefreshController?.abort();
    manualRefreshController = null;
    if (copyBrewTimer !== 0) {
      window.clearTimeout(copyBrewTimer);
      copyBrewTimer = 0;
    }
  };
});

let recommendedSlotId = $derived(
  resolveRecommendedSlotId(siteState.visitorPlatform, siteState.visitorArch),
);
let recommendedAsset = $derived(manifest.assets[recommendedSlotId]);

let recommendedMeta = $derived.by(() => {
  const p = siteState.visitorPlatform;
  const a = siteState.visitorArch;
  switch (p) {
    case 'macos':
      return {
        osLabel: 'macOS',
        archLabel: 'Apple Silicon (ARM64)',
        formatLabel: isZh
          ? 'DMG 安装镜像 · 支持验签自升级'
          : 'DMG Disk Image · Verified Auto-Update',
        note: isZh
          ? 'macOS 14–27 原生液态玻璃，USB 有线与蓝牙双模直控'
          : 'Native Liquid Glass on macOS 14–27 with USB & Bluetooth',
      };
    case 'windows':
      return {
        osLabel: 'Windows',
        archLabel: 'x86_64 (x64)',
        formatLabel: isZh ? 'EXE 安装包 · 支持验签自升级' : 'EXE Installer · Verified Auto-Update',
        note: isZh
          ? 'Windows 10/11 多声卡精准识别，托盘常驻与全局热键'
          : 'Windows 10/11 multi-DAC lock, system tray & global hotkeys',
      };
    case 'linux':
      return {
        osLabel: 'Linux',
        archLabel: a === 'arm64' ? 'ARM64 (aarch64)' : 'x86_64 (amd64)',
        formatLabel: isZh
          ? 'AppImage 通用推荐 · 支持验签自升级'
          : 'AppImage Universal · Verified Auto-Update',
        note: isZh
          ? '开箱适配 PipeWire / ALSA，下方可切换 DEB / Pacman / RPM'
          : 'PipeWire & ALSA ready; switch to DEB, Pacman, or RPM below',
      };
    case 'android':
      return {
        osLabel: 'Android',
        archLabel: 'ARM64-v8a',
        formatLabel: isZh ? 'ARM64 通用 APK · 推荐' : 'ARM64 Universal APK',
        note: isZh
          ? '免 Root 蓝牙无线控制、社区调音、只读 AI 与无线升级'
          : 'Rootless Bluetooth control, Hub tuning, AI advisor & wireless OTA',
      };
    case 'ios':
      return {
        osLabel: 'iOS',
        archLabel: 'ARM64',
        formatLabel: isZh ? 'IPA 发行包 · 纯蓝牙无线' : 'IPA Package · Pure Bluetooth',
        note: isZh
          ? 'iOS 17–27 原生液态玻璃底栏，免转接头蓝牙直连'
          : 'Native Liquid Glass tabs on iOS 17–27, direct Bluetooth',
      };
  }
});

async function refreshFromGithubReleases() {
  if (checkingRelease) {
    return;
  }
  manualRefreshController?.abort();
  const controller = new AbortController();
  manualRefreshController = controller;
  checkingRelease = true;
  try {
    const result = await fetchDualChannelReleasesWithStatus({
      signal: controller.signal,
      bypassCache: true,
    });
    if (controller.signal.aborted || result.status === 'aborted') {
      return;
    }
    if (result.state) {
      const keepPreview =
        activeChannel === 'preview' &&
        Boolean(result.state.preview) &&
        (result.state.hasNewerPreview || !result.state.stable);
      dualState = result.state;
      activeChannel = keepPreview ? 'preview' : result.state.defaultChannel;
      checkFeedback = 'hydrated';
    } else {
      checkFeedback = result.status === 'rate-limited' ? 'rate-limited' : 'fallback';
    }
  } finally {
    if (manualRefreshController === controller) {
      manualRefreshController = null;
      checkingRelease = false;
    }
  }
}

async function copyHeroBrew() {
  try {
    await navigator.clipboard.writeText(HOMEBREW_CASK_SNIPPET);
    copiedHeroBrew = true;
    if (copyBrewTimer !== 0) {
      window.clearTimeout(copyBrewTimer);
    }
    copyBrewTimer = window.setTimeout(() => {
      copyBrewTimer = 0;
      copiedHeroBrew = false;
    }, 1800);
  } catch {
    // 忽略受限剪贴板
  }
}
</script>

<section id="download" class="border-t border-[var(--border)] bg-[var(--bg-subtle)] py-20 sm:py-28">
  <div class="mx-auto max-w-[1100px] px-4 sm:px-6 lg:px-8">
    <!-- 顶部极简标题与版本同步 -->
    <div
      class="flex flex-col justify-between gap-4 sm:flex-row sm:items-end"
      {@attach scrollReveal({ delayMs: 0 })}
    >
      <div class="min-w-0">
        <div class="flex flex-wrap items-center gap-2.5">
          <h2 class="text-2xl font-bold tracking-tight text-[var(--ink)] sm:text-[2.25rem]">
            {isZh ? '免费下载' : 'Download'}
          </h2>
          {#if isPreviewChannel}
            <span
              class="font-metrology inline-flex items-center rounded-full border border-[color-mix(in_srgb,var(--caution)_28%,transparent)] bg-[var(--caution-soft)] px-2.5 py-0.5 text-xs font-semibold text-[var(--caution)]"
            >
              {previewBadgeText}
            </span>
          {/if}
        </div>
        <p class="mt-2.5 text-base text-[var(--ink-secondary)]">
          {#if isPreviewChannel && manifest.tagName}
            {isZh
              ? `当前为预览版 ${manifest.tagName}${manifest.publishedAt ? ` · ${manifest.publishedAt}` : ''}（基于 dev 分支构建，与正式版享有同等完整签名与构建溯源）；桌面端可在「设置 → 应用更新」开启「接收预览版更新」。`
              : `Preview ${manifest.tagName}${manifest.publishedAt ? ` · ${manifest.publishedAt}` : ''}, built from dev with the same complete signing and build provenance as stable releases. On desktop, enable "Receive preview updates" in Settings → Updates.`}
          {:else if manifest.tagName}
            {isZh
              ? `当前版本 ${manifest.tagName}${manifest.publishedAt ? ` · ${manifest.publishedAt}` : ''}，经 GitHub Releases 透明分发。`
              : `Version ${manifest.tagName}${manifest.publishedAt ? ` · ${manifest.publishedAt}` : ''} via GitHub Releases.`}
          {:else if checkFeedback === 'rate-limited'}
            {isZh
              ? 'GitHub 接口请求频率受限，稍后再试；点击下方按钮仍可直接前往 GitHub Releases 下载。'
              : 'GitHub API rate limit reached — download buttons still link straight to GitHub Releases.'}
          {:else if checkFeedback === 'fallback'}
            {isZh
              ? '暂未连上版本接口，点击下方按钮仍可直接前往 GitHub Releases 下载。'
              : 'Metadata offline — download buttons still link straight to GitHub Releases.'}
          {:else}
            {isZh
              ? '自动匹配你的系统与芯片架构，开源免费，经 GitHub Releases 分发。'
              : 'Auto-matched to your OS and architecture, free and open source via GitHub Releases.'}
          {/if}
        </p>
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-2">
        {#if dualState.hasNewerPreview}
          <SiteSpringSegment
            options={channelOptions}
            value={activeChannel}
            onchange={(next) => (activeChannel = next)}
            role="radiogroup"
            variant="glass"
            layout="row"
            radius="var(--r-pill)"
            ariaLabel={isZh ? '选择下载通道' : 'Select release channel'}
            containerClass="gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] p-1"
            itemClass="whitespace-nowrap rounded-full px-3 py-1 text-xs font-medium"
          >
            {#snippet item(opt, active)}
              <span class={['relative z-10', active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]']}>
                {opt.label}
              </span>
            {/snippet}
          </SiteSpringSegment>
        {/if}

        <SiteTactileButton
          variant="secondary"
          size="sm"
          disabled={checkingRelease}
          ariaLabel={isZh ? '重新同步最新版本信息' : 'Refresh latest release metadata'}
          title={isZh ? '重新同步 GitHub Releases 最新版本信息' : 'Refresh latest GitHub Releases metadata'}
          onclick={refreshFromGithubReleases}
        >
          <RefreshCw size={14} aria-hidden="true" class={checkingRelease ? 'animate-spin' : ''} />
          <span>
            {checkingRelease
              ? isZh
                ? '同步中…'
                : 'Syncing…'
              : manifest.tagName
                ? manifest.tagName
                : isZh
                  ? '同步最新版本'
                  : 'Check Latest'}
          </span>
        </SiteTactileButton>

        <SiteTactileButton
          href={RELEASES_ALL_URL}
          target="_blank"
          rel="noopener noreferrer"
          variant="ghost"
          size="sm"
          iconMotion="external"
        >
          <span>{isZh ? '更新日志' : 'Releases'}</span>
          <ArrowUpRight size={14} aria-hidden="true" />
        </SiteTactileButton>
      </div>
    </div>

    <!-- 第一层：「为你推荐」主下载卡 -->
    <div
      {@attach spotlightCard}
      {@attach scrollReveal({ delayMs: 40 })}
      class="site-card site-card-spotlight download-hero-card mt-8 p-6 sm:p-8"
    >
      <span class="download-hero-beam pointer-events-none absolute top-0 right-8 left-8 h-[2px]" aria-hidden="true"></span>

      <div class="flex flex-col justify-between gap-6 lg:flex-row lg:items-center">
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-2">
            <span
              class="rounded-full bg-[var(--accent)] px-2.5 py-0.5 text-xs font-semibold text-[var(--on-accent)]"
            >
              {isZh ? '为你推荐' : 'Recommended'}
            </span>
            {#if isPreviewChannel}
              <span
                class="font-metrology rounded-full border border-[color-mix(in_srgb,var(--caution)_28%,transparent)] bg-[var(--caution-soft)] px-2.5 py-0.5 text-xs font-semibold text-[var(--caution)]"
              >
                {previewBadgeText}
              </span>
            {/if}
            <span
              class="font-metrology inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 py-0.5 text-xs font-medium text-[var(--ink-secondary)]"
            >
              <Cpu size={12} aria-hidden="true" />
              <span>{recommendedMeta.osLabel} · {recommendedMeta.archLabel}</span>
            </span>
            {#if formatBytes(recommendedAsset.sizeBytes)}
              <span class="font-metrology text-xs text-[var(--ink-muted)]">
                {formatBytes(recommendedAsset.sizeBytes)}
              </span>
            {/if}
          </div>

          <h3 class="mt-3.5 text-xl font-bold text-[var(--ink)] sm:text-2xl">
            {recommendedMeta.formatLabel}
          </h3>
          <p class="mt-1.5 text-sm text-[var(--ink-secondary)]">
            {recommendedMeta.note}
          </p>
          <div class="font-metrology mt-3 truncate text-xs text-[var(--ink-muted)]" title={recommendedAsset.fileName}>
            {recommendedAsset.fileName}
          </div>

          {#if isIntelMac}
            <div
              role="note"
              class="mt-3.5 flex items-start gap-2 rounded-[var(--r-control)] border border-[color-mix(in_srgb,var(--caution)_38%,var(--border))] bg-[var(--caution-soft)] px-3.5 py-2.5 text-xs leading-relaxed text-[var(--ink)]"
            >
              <AlertTriangle size={14} aria-hidden="true" class="mt-0.5 shrink-0 text-[var(--caution)]" />
              <span>
                {isZh
                  ? '检测到 Intel Mac（x86_64）：预编译 DMG 与 Homebrew Cask 仅支持 Apple Silicon（M1 及以上），Intel 机型请参考'
                  : 'Intel Mac (x86_64) detected: prebuilt DMG and Homebrew Cask require Apple Silicon (M1+). Intel Macs should follow the '}
                <a
                  href={PACKAGING_GUIDE_URL}
                  target="_blank"
                  rel="noopener noreferrer"
                  class="font-medium text-[var(--accent)] underline"
                >
                  {isZh ? '源码构建指南' : 'source build guide'}
                </a>
                {isZh ? '自行编译。' : '.'}
              </span>
            </div>
          {/if}
        </div>

        <div class="flex shrink-0 flex-wrap items-center gap-2.5">
          <SiteTactileButton
            href={recommendedAsset.downloadUrl}
            target="_blank"
            rel="noopener noreferrer"
            variant="primary"
            size="lg"
            iconMotion="download"
          >
            <ArrowDownToLine size={17} aria-hidden="true" />
            <span>
              {isIntelMac
                ? isZh
                  ? '下载 macOS (ARM64)'
                  : 'Download macOS (ARM64)'
                : isZh
                  ? `立即下载 ${recommendedMeta.osLabel} 版`
                  : `Download for ${recommendedMeta.osLabel}`}
            </span>
          </SiteTactileButton>

          {#if siteState.visitorPlatform === 'macos' && !isIntelMac && !isPreviewChannel}
            <SiteTactileButton
              variant="secondary"
              size="lg"
              title={HOMEBREW_CASK_SNIPPET}
              onclick={copyHeroBrew}
            >
              <span class="stable-inline-stack justify-items-center">
                <span
                  class="stable-stack-item inline-flex items-center gap-1.5"
                  data-active={copiedHeroBrew ? 'true' : 'false'}
                  aria-hidden={!copiedHeroBrew ? 'true' : undefined}
                >
                  <span class="icon-spring-pop inline-flex"><Check size={15} aria-hidden="true" /></span>
                  <span>{isZh ? '已复制 Brew 命令' : 'Copied Brew'}</span>
                </span>
                <span
                  class="stable-stack-item inline-flex items-center gap-1.5"
                  data-active={!copiedHeroBrew ? 'true' : 'false'}
                  aria-hidden={copiedHeroBrew ? 'true' : undefined}
                >
                  <Copy size={15} aria-hidden="true" />
                  <span class="font-metrology text-sm">brew install --cask</span>
                </span>
              </span>
            </SiteTactileButton>
          {/if}
        </div>
      </div>
    </div>

    <!-- 第二层：单聚焦 OS Tab 架构与格式工作台 -->
    <DownloadOsWorkbench {manifest} />

    <!-- 底部折叠区：SHA-256 校验与全部 18 个发行包直链总表 -->
    <DownloadManifestDetails {manifest} />
  </div>
</section>

<style>
  .download-hero-card {
    border-color: color-mix(in srgb, var(--accent) 34%, var(--border));
  }

  .download-hero-beam {
    position: absolute;
    z-index: 3;
    background: linear-gradient(90deg, transparent, var(--accent), var(--warm), transparent);
    opacity: 0.85;
  }
</style>
