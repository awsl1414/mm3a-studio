<script lang="ts">
import {
  AlertTriangle,
  ArrowDownToLine,
  ArrowUpRight,
  Check,
  Copy,
  Laptop,
  Monitor,
  Smartphone,
  Terminal,
} from '@lucide/svelte';
import {
  buildLinuxInstallCommand,
  CLI_SOURCE_SNIPPET,
  HOMEBREW_CASK_SNIPPET,
  HOMEBREW_CLI_SNIPPET,
  HOMEBREW_TAP_URL,
  isHomebrewCliSupported,
  isIntelMacVisitor,
  PACKAGING_GUIDE_URL,
} from '../lib/download-catalog';
import {
  type CliArchId,
  formatBytes,
  type LinuxFormatId,
  type ReleaseManifestState,
  resolveCliSlotId,
  resolveDefaultCliArch,
  resolveLinuxSlotId,
  resolveWindowsSlotId,
  type WindowsFormatId,
} from '../lib/release-manifest';
import { scrollReveal, spotlightCard } from '../lib/site-motion';
import { siteState, type VisitorArch, type VisitorPlatform } from '../lib/site-state.svelte';
import SiteSpringSegment, { type SpringSegmentOption } from './ui/SiteSpringSegment.svelte';
import SiteTactileButton from './ui/SiteTactileButton.svelte';

type DownloadTabId = VisitorPlatform | 'cli';
type CopyTarget = 'macos-brew' | 'linux-cmd' | 'cli-brew' | 'cli-source';

interface Props {
  manifest: ReleaseManifestState;
}

let { manifest }: Props = $props();

let activeTab = $state<DownloadTabId>(siteState.visitorPlatform);
let windowsFormat = $state<WindowsFormatId>('exe');
let linuxArch = $state<VisitorArch>(siteState.visitorArch);
let linuxFormat = $state<LinuxFormatId>('appimage');
let cliArch = $state<CliArchId>(
  resolveDefaultCliArch(siteState.visitorPlatform, siteState.visitorArch),
);
let copiedBox = $state<CopyTarget | null>(null);
let copyTimer = 0;
let userPickedLinuxArch = false;
let userPickedCliArch = false;

$effect(() => {
  const detectedArch = siteState.visitorArch;
  const detectedPlatform = siteState.visitorPlatform;
  if (!userPickedLinuxArch) {
    linuxArch = detectedArch;
  }
  if (!userPickedCliArch) {
    cliArch = resolveDefaultCliArch(detectedPlatform, detectedArch);
  }
});

$effect(() => {
  return () => {
    if (copyTimer !== 0) {
      window.clearTimeout(copyTimer);
      copyTimer = 0;
    }
  };
});

let isZh = $derived(siteState.locale === 'zh-CN');
let isPreview = $derived(manifest.source === 'github-api' && manifest.channel === 'preview');
let isIntelMac = $derived(isIntelMacVisitor(siteState.visitorPlatform, siteState.visitorArch));
let cliHomebrewSupported = $derived(isHomebrewCliSupported(cliArch));

let osTabOptions = $derived<readonly SpringSegmentOption<DownloadTabId>[]>([
  { value: 'macos', label: 'macOS' },
  { value: 'windows', label: 'Windows' },
  { value: 'linux', label: 'Linux' },
  { value: 'android', label: 'Android' },
  { value: 'ios', label: 'iOS' },
  { value: 'cli', label: 'CLI' },
]);

let windowsFormatOptions = $derived<readonly SpringSegmentOption<WindowsFormatId>[]>([
  { value: 'exe', label: isZh ? '安装包 (.exe · 推荐)' : 'Installer (.exe · Recommended)' },
  { value: 'msi', label: isZh ? '企业静默 (.msi)' : 'Enterprise (.msi)' },
]);

let linuxArchOptions = $derived<readonly SpringSegmentOption<VisitorArch>[]>([
  { value: 'x64', label: isZh ? 'x86_64（常用 PC）' : 'x86_64 (Standard PC)' },
  { value: 'arm64', label: isZh ? 'ARM64（树莓派 / Arch ARM）' : 'ARM64 (Pi / Arch ARM)' },
]);

let linuxFormatOptions = $derived<readonly SpringSegmentOption<LinuxFormatId>[]>([
  { value: 'appimage', label: isZh ? 'AppImage（推荐）' : 'AppImage (Recommended)' },
  { value: 'deb', label: 'DEB (Debian / Ubuntu)' },
  { value: 'pacman', label: 'Pacman (Arch)' },
  { value: 'rpm', label: 'RPM (Fedora)' },
]);

let cliArchOptions = $derived<readonly SpringSegmentOption<CliArchId>[]>([
  { value: 'macos-arm64', label: 'macOS ARM64' },
  { value: 'linux-x64', label: 'Linux x86_64' },
  { value: 'linux-arm64', label: 'Linux ARM64' },
  { value: 'windows-x64', label: 'Windows x64' },
]);

let macAsset = $derived(manifest.assets['macos-arm64-dmg']);
let activeWindowsAsset = $derived(manifest.assets[resolveWindowsSlotId(windowsFormat)]);
let activeLinuxAsset = $derived(manifest.assets[resolveLinuxSlotId(linuxArch, linuxFormat)]);
let apkAsset = $derived(manifest.assets['android-arm64-apk']);
let ipaAsset = $derived(manifest.assets['ios-arm64-ipa']);
let activeCliAsset = $derived(manifest.assets[resolveCliSlotId(cliArch)]);

let linuxInstallHint = $derived.by(() => {
  const cmd = buildLinuxInstallCommand(linuxFormat, activeLinuxAsset.fileName);
  switch (linuxFormat) {
    case 'pacman':
      return {
        label: isPreview
          ? isZh
            ? 'Arch Linux / Manjaro 本地安装命令（预览版）'
            : 'Install preview on Arch Linux / Manjaro'
          : isZh
            ? 'Arch Linux / Manjaro 本地安装命令'
            : 'Install on Arch Linux / Manjaro',
        cmd,
        note: isZh
          ? '自动配置免 Root USB 权限规则，支持 Arch 与 Arch ARM。AUR 双通道：正式版 mm3a-studio-bin，预览版 mm3a-studio-pre-bin。由 Pacman / AUR 统一更新（如 yay -Syu mm3a-studio-bin 或 mm3a-studio-pre-bin）；应用内会提醒新版本并给出升级命令，不原地覆写托管文件。'
          : 'Configures rootless USB rules for Arch and Arch ARM. AUR: mm3a-studio-bin (stable) and mm3a-studio-pre-bin (preview). Updated by Pacman / AUR (e.g. yay -Syu mm3a-studio-bin or mm3a-studio-pre-bin); the app notifies with the upgrade command without overwriting managed files.',
      };
    case 'deb':
      return {
        label: isZh ? 'Debian / Ubuntu 安装命令' : 'Install on Debian / Ubuntu',
        cmd,
        note: isZh
          ? '自动补齐依赖并写入免 Root USB 权限规则。由 APT / DEB 统一更新（如 sudo apt install ./新版本.deb）；应用内会提醒新版本并给出升级命令，不原地覆写托管文件。'
          : 'Resolves dependencies and installs rootless USB rules. Updated via APT / DEB (e.g. sudo apt install ./new.deb); the app notifies with the upgrade command without overwriting managed files.',
      };
    case 'rpm':
      return {
        label: isZh ? 'Fedora / openSUSE / RHEL 安装命令' : 'Install on Fedora / openSUSE',
        cmd,
        note: isZh
          ? '自动配置免 Root USB 权限规则。由 DNF / RPM 统一更新（如 sudo dnf upgrade ./新版本.rpm）；应用内会提醒新版本并给出升级命令，不原地覆写托管文件。'
          : 'Configures rootless USB device rules. Updated via DNF / RPM (e.g. sudo dnf upgrade ./new.rpm); the app notifies with the upgrade command without overwriting managed files.',
      };
    case 'appimage':
      return {
        label: isZh
          ? '便携运行（支持应用内验签自升级）'
          : 'Run portable AppImage (verified auto-update)',
        cmd,
        note: isZh
          ? '免安装即开即用，支持应用内验签一键自升级；如需免 Root USB 权限，可在仓库目录运行 make install-udev。'
          : 'Portable with verified one-click in-app auto-update; run make install-udev for rootless USB.',
      };
  }
});

async function copySnippet(content: string, box: CopyTarget) {
  try {
    await navigator.clipboard.writeText(content);
    copiedBox = box;
    if (copyTimer !== 0) {
      window.clearTimeout(copyTimer);
    }
    copyTimer = window.setTimeout(() => {
      copyTimer = 0;
      if (copiedBox === box) {
        copiedBox = null;
      }
    }, 1800);
  } catch {
    // 忽略受限剪贴板
  }
}

function sizeText(sizeBytes: number | null): string {
  const s = formatBytes(sizeBytes);
  return s ? ` · ${s}` : '';
}
</script>

{#snippet copyToggle(isCopied: boolean, idleLabel: string)}
  <span class="stable-inline-stack justify-items-center">
    <span
      class="stable-stack-item inline-flex items-center gap-1.5"
      data-active={isCopied ? 'true' : 'false'}
      aria-hidden={!isCopied ? 'true' : undefined}
    >
      <span class="icon-spring-pop inline-flex"><Check size={13} aria-hidden="true" /></span>
      <span>{isZh ? '已复制' : 'Copied'}</span>
    </span>
    <span
      class="stable-stack-item inline-flex items-center gap-1.5"
      data-active={!isCopied ? 'true' : 'false'}
      aria-hidden={isCopied ? 'true' : undefined}
    >
      <Copy size={13} aria-hidden="true" />
      <span>{idleLabel}</span>
    </span>
  </span>
{/snippet}

<div
  {@attach spotlightCard}
  {@attach scrollReveal({ delayMs: 90 })}
  class="site-card site-card-spotlight mt-6 p-6 sm:p-8"
>
  <div class="flex flex-col justify-between gap-4 border-b border-[var(--border-subtle)] pb-5 md:flex-row md:items-center">
    <div>
      <h3 class="text-base font-semibold text-[var(--ink)]">
        {isZh ? '按平台选择架构与格式' : 'Other Platforms, Architectures & Formats'}
      </h3>
      <p class="mt-0.5 text-xs text-[var(--ink-muted)]">
        {isZh
          ? '默认选中你当前系统，可随时切换其他设备或发行版格式。'
          : 'Defaults to your current OS; switch to pick any architecture or package format.'}
      </p>
    </div>

    <SiteSpringSegment
      options={osTabOptions}
      value={activeTab}
      onchange={(next) => (activeTab = next)}
      role="tablist"
      variant="glass"
      layout="grid"
      radius="12px"
      idPrefix="download-os"
      controlsId="download-os-panel"
      ariaLabel={isZh ? '选择下载平台' : 'Select download platform'}
      containerClass="grid-cols-3 gap-1 rounded-2xl border border-[var(--border)] bg-[var(--bg-subtle)] p-1 sm:inline-flex sm:flex-nowrap"
      itemClass="whitespace-nowrap rounded-xl px-3 py-1.5 text-center text-xs font-medium sm:px-3.5 sm:text-sm"
    >
      {#snippet item(opt, active)}
        <span class={['relative z-10', active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]']}>
          {opt.label}
        </span>
      {/snippet}
    </SiteSpringSegment>
  </div>

  <div
    id="download-os-panel"
    class="pt-6"
    role="tabpanel"
    aria-labelledby={`download-os-tab-${activeTab}`}
  >
    {#if activeTab === 'macos'}
      <div class="space-y-5">
        <div class="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
          <div class="flex items-start gap-3.5">
            <span class="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]">
              <Laptop size={19} aria-hidden="true" />
            </span>
            <div>
              <div class="flex flex-wrap items-center gap-2">
                <span class="text-base font-semibold text-[var(--ink)]">macOS Apple Silicon (ARM64)</span>
                <span class="rounded-full bg-[var(--safe-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--safe)]">
                  {isZh ? '已实机验证' : 'Hardware Verified'}
                </span>
              </div>
              <div class="font-metrology mt-1 text-xs text-[var(--ink-muted)]">
                {macAsset.fileName}{sizeText(macAsset.sizeBytes)}
              </div>
              <p class="mt-1.5 mb-0 text-xs text-[var(--ink-secondary)]">
                {isZh
                  ? '支持 macOS 14–27（仅 Apple Silicon M1 及以上机型），包含主控台、菜单栏小窗与可选透明桌面伙伴；直接安装 DMG 支持应用内验签一键自升级。'
                  : 'macOS 14–27 (Apple Silicon M1+ only) with Studio, Menu Bar Popover, and optional Desktop Companion; direct DMG installs support verified one-click auto-update.'}
              </p>
              <p
                class={[
                  'mt-1.5 mb-0 flex items-center gap-1.5 text-xs',
                  isIntelMac ? 'font-medium text-[var(--caution)]' : 'text-[var(--ink-muted)]',
                ]}
              >
                {#if isIntelMac}
                  <AlertTriangle size={13} aria-hidden="true" class="shrink-0" />
                {/if}
                <span>
                  {isZh
                    ? '暂不提供 Intel Mac（x86_64）预编译包，Intel 机型请查阅'
                    : 'Prebuilt DMG & Cask are Apple Silicon only; Intel Macs can build from source via the '}
                  <a
                    href={PACKAGING_GUIDE_URL}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="text-[var(--accent)] underline"
                  >
                    {isZh ? '源码构建说明' : 'build guide'}
                  </a>
                  {isZh ? '。' : '.'}
                </span>
              </p>
            </div>
          </div>

          <SiteTactileButton
            href={macAsset.downloadUrl}
            target="_blank"
            rel="noopener noreferrer"
            variant="primary"
            size="md"
            iconMotion="download"
            className="shrink-0"
          >
            <ArrowDownToLine size={15} aria-hidden="true" />
            <span>{isZh ? '下载 DMG 镜像' : 'Download DMG'}</span>
          </SiteTactileButton>
        </div>

        <div class="flex flex-col justify-between gap-3 border-t border-[var(--border-subtle)] pt-4 sm:flex-row sm:items-center">
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-2 text-xs font-medium text-[var(--ink)]">
              <span>{isZh ? 'Homebrew Cask 一键安装' : 'Install via Homebrew Cask'}</span>
              <a
                href={HOMEBREW_TAP_URL}
                target="_blank"
                rel="noopener noreferrer"
                class="font-metrology inline-flex items-center gap-0.5 text-[11px] text-[var(--accent)] no-underline hover:underline"
              >
                <span>awsl1414/tap</span>
                <ArrowUpRight size={11} aria-hidden="true" />
              </a>
              {#if isPreview}
                <span class="text-[11px] font-normal text-[var(--ink-muted)]">
                  {isZh ? '仅同步稳定版，预览版请下载上方 DMG' : 'Stable only; use the DMG above for preview'}
                </span>
              {/if}
            </div>
            <pre class="font-metrology mt-1.5 mb-0 overflow-x-auto text-xs text-[var(--ink-secondary)]"><code>{HOMEBREW_CASK_SNIPPET}</code></pre>
            <p class="mt-1.5 mb-0 text-xs text-[var(--ink-muted)]">
              {isZh
                ? '通过 Homebrew 安装的版本由 brew upgrade --cask mm3a-studio 统一更新；应用内仍会提醒新版本并给出命令，不原地覆写托管文件。'
                : 'Homebrew installs update via brew upgrade --cask mm3a-studio; the app still notifies you with the command without overwriting managed files.'}
            </p>
          </div>

          <SiteTactileButton
            variant="outline"
            size="sm"
            onclick={() => copySnippet(HOMEBREW_CASK_SNIPPET, 'macos-brew')}
            className="shrink-0 self-start sm:self-center"
          >
            {@render copyToggle(copiedBox === 'macos-brew', isZh ? '复制命令' : 'Copy')}
          </SiteTactileButton>
        </div>
      </div>

    {:else if activeTab === 'windows'}
      <div class="space-y-5">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="flex items-center gap-2 text-xs text-[var(--ink-secondary)]">
            <Monitor size={15} aria-hidden="true" class="text-[var(--accent)]" />
            <span class="font-semibold text-[var(--ink)]">Windows 10 / 11 · x86_64 (x64)</span>
          </div>

          <SiteSpringSegment
            options={windowsFormatOptions}
            value={windowsFormat}
            onchange={(next) => (windowsFormat = next)}
            role="radiogroup"
            variant="accent"
            layout="grid"
            radius="10px"
            ariaLabel={isZh ? '选择 Windows 安装包格式' : 'Select Windows package format'}
            containerClass="w-full grid-cols-1 gap-1 rounded-[14px] border border-[var(--border)] bg-[var(--bg-subtle)] p-1 sm:inline-flex sm:w-auto sm:flex-nowrap"
            itemClass="whitespace-nowrap rounded-[10px] px-3 py-1.5 text-center text-xs font-medium"
          >
            {#snippet item(opt, active)}
              <span class={['relative z-10', active ? 'font-semibold text-[var(--on-accent)]' : 'text-[var(--ink-secondary)]']}>
                {opt.label}
              </span>
            {/snippet}
          </SiteSpringSegment>
        </div>

        <div class="flex flex-col justify-between gap-4 border-t border-[var(--border-subtle)] pt-5 sm:flex-row sm:items-center">
          <div>
            <div class="flex flex-wrap items-center gap-2">
              <span class="text-base font-semibold text-[var(--ink)]">
                {windowsFormat === 'exe'
                  ? isZh
                    ? 'x64 标准安装包 (.exe)'
                    : 'x64 Standard Installer (.exe)'
                  : isZh
                    ? 'x64 企业静默安装包 (.msi)'
                    : 'x64 Enterprise Installer (.msi)'}
              </span>
              {#if windowsFormat === 'exe'}
                <span class="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--accent)]">
                  {isZh ? '默认推荐 · 支持自升级' : 'Recommended · Auto-Update'}
                </span>
              {/if}
            </div>
            <div class="font-metrology mt-1 text-xs text-[var(--ink-muted)]">
              {activeWindowsAsset.fileName}{sizeText(activeWindowsAsset.sizeBytes)}
            </div>
            <p class="mt-1.5 mb-0 text-xs text-[var(--ink-secondary)]">
              {windowsFormat === 'exe'
                ? isZh
                  ? '双击一步安装，支持应用内验签一键自升级，升级自动保留本地调音库。'
                  : 'One-click setup with verified in-app auto-update while preserving your local EQ library.'
                : isZh
                  ? '标准 Windows Installer 格式，适合企业域控或静默部署，随管理工具或新包覆盖更新。'
                  : 'Standard Windows Installer package for managed or silent enterprise deployment; update via your deployment tool or newer MSI.'}
            </p>
          </div>

          <SiteTactileButton
            href={activeWindowsAsset.downloadUrl}
            target="_blank"
            rel="noopener noreferrer"
            variant="primary"
            size="md"
            iconMotion="download"
            className="shrink-0"
          >
            <ArrowDownToLine size={15} aria-hidden="true" />
            <span>
              {windowsFormat === 'exe'
                ? isZh
                  ? '下载 EXE 安装包'
                  : 'Download EXE'
                : isZh
                  ? '下载 MSI 安装包'
                  : 'Download MSI'}
            </span>
          </SiteTactileButton>
        </div>
      </div>

    {:else if activeTab === 'linux'}
      <div class="space-y-5">
        <div class="flex flex-col gap-3.5">
          <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-4">
            <span class="w-16 shrink-0 text-xs font-medium text-[var(--ink-muted)]">
              {isZh ? '芯片架构' : 'Arch'}
            </span>
            <SiteSpringSegment
              options={linuxArchOptions}
              value={linuxArch}
              onchange={(next) => {
                userPickedLinuxArch = true;
                linuxArch = next;
              }}
              role="radiogroup"
              variant="glass"
              layout="grid"
              radius="10px"
              ariaLabel={isZh ? '选择 Linux 架构' : 'Select Linux architecture'}
              containerClass="w-full grid-cols-1 gap-1 rounded-[14px] border border-[var(--border)] bg-[var(--bg-subtle)] p-1 sm:inline-flex sm:w-auto sm:flex-nowrap"
              itemClass="whitespace-nowrap rounded-[10px] px-3 py-1.5 text-center text-xs font-medium"
            >
              {#snippet item(opt, active)}
                <span class={['relative z-10', active ? 'font-semibold text-[var(--ink)]' : 'text-[var(--ink-secondary)]']}>
                  {opt.label}
                </span>
              {/snippet}
            </SiteSpringSegment>
          </div>

          <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-4">
            <span class="w-16 shrink-0 text-xs font-medium text-[var(--ink-muted)]">
              {isZh ? '安装格式' : 'Format'}
            </span>
            <SiteSpringSegment
              options={linuxFormatOptions}
              value={linuxFormat}
              onchange={(next) => (linuxFormat = next)}
              role="radiogroup"
              variant="accent"
              layout="grid"
              radius="10px"
              ariaLabel={isZh ? '选择 Linux 安装格式' : 'Select Linux package format'}
              containerClass="w-full grid-cols-2 gap-1 rounded-[14px] border border-[var(--border)] bg-[var(--bg-subtle)] p-1 sm:inline-flex sm:w-auto sm:flex-nowrap"
              itemClass="whitespace-nowrap rounded-[10px] px-2.5 py-1.5 text-center text-xs font-medium sm:px-3"
            >
              {#snippet item(opt, active)}
                <span class={['relative z-10', active ? 'font-semibold text-[var(--on-accent)]' : 'text-[var(--ink-secondary)]']}>
                  {opt.label}
                </span>
              {/snippet}
            </SiteSpringSegment>
          </div>
        </div>

        <div class="flex flex-col justify-between gap-4 border-t border-[var(--border-subtle)] pt-5 sm:flex-row sm:items-center">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <span class="text-base font-semibold text-[var(--ink)]">
                Linux · {linuxArch === 'arm64' ? 'ARM64' : 'x86_64'} · {linuxFormat === 'pacman' ? 'Pacman' : linuxFormat.toUpperCase()}
              </span>
              {#if linuxFormat === 'appimage'}
                <span class="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--accent)]">
                  {isZh ? '通用推荐 · 支持自升级' : 'Universal · Auto-Update'}
                </span>
              {/if}
            </div>
            <div class="font-metrology mt-1 truncate text-xs text-[var(--ink-muted)]" title={activeLinuxAsset.fileName}>
              {activeLinuxAsset.fileName}{sizeText(activeLinuxAsset.sizeBytes)}
            </div>
            <p class="mt-1.5 mb-0 text-xs text-[var(--ink-secondary)]">
              {linuxInstallHint.note}
            </p>
          </div>

          <SiteTactileButton
            href={activeLinuxAsset.downloadUrl}
            target="_blank"
            rel="noopener noreferrer"
            variant="primary"
            size="md"
            iconMotion="download"
            className="shrink-0"
          >
            <ArrowDownToLine size={15} aria-hidden="true" />
            <span>{isZh ? '下载安装包' : 'Download Package'}</span>
          </SiteTactileButton>
        </div>

        <div class="flex flex-col justify-between gap-2.5 border-t border-[var(--border-subtle)] pt-4 sm:flex-row sm:items-center">
          <div class="min-w-0 flex-1">
            <div class="text-xs font-medium text-[var(--ink-muted)]">{linuxInstallHint.label}</div>
            <code class="font-metrology mt-1 block overflow-x-auto whitespace-nowrap text-xs text-[var(--ink)]">
              {linuxInstallHint.cmd}
            </code>
          </div>

          <SiteTactileButton
            variant="outline"
            size="sm"
            onclick={() => copySnippet(linuxInstallHint.cmd, 'linux-cmd')}
            className="shrink-0 self-start sm:self-center"
          >
            {@render copyToggle(copiedBox === 'linux-cmd', isZh ? '复制命令' : 'Copy')}
          </SiteTactileButton>
        </div>
      </div>

    {:else if activeTab === 'android'}
      <div class="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
        <div class="flex items-start gap-3.5">
          <span class="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]">
            <Smartphone size={19} aria-hidden="true" />
          </span>
          <div>
            <div class="flex flex-wrap items-center gap-2">
              <span class="text-base font-semibold text-[var(--ink)]">Android · ARM64-v8a</span>
              <span class="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--accent)]">
                {isZh ? 'ARM64 推荐' : 'ARM64 Recommended'}
              </span>
            </div>
            <div class="font-metrology mt-1 text-xs text-[var(--ink-muted)]">
              {apkAsset.fileName}{sizeText(apkAsset.sizeBytes)}
            </div>
            <p class="mt-1.5 mb-0 text-xs text-[var(--ink-secondary)]">
              {isZh
                ? '适配 Android 10–17 全面屏，支持蓝牙无线控制、社区调音、只读 AI 与无线固件升级（暂不支持 Android USB 有线控制）。'
                : 'Android 10–17 Edge-to-Edge app with Bluetooth control, Hub presets, read-only AI, and wireless OTA (Bluetooth only).'}
            </p>
          </div>
        </div>

        <SiteTactileButton
          href={apkAsset.downloadUrl}
          target="_blank"
          rel="noopener noreferrer"
          variant="primary"
          size="md"
          iconMotion="download"
          className="shrink-0"
        >
          <ArrowDownToLine size={15} aria-hidden="true" />
          <span>{isZh ? '下载 Android APK' : 'Download APK'}</span>
        </SiteTactileButton>
      </div>

    {:else if activeTab === 'ios'}
      <div class="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
        <div class="flex items-start gap-3.5">
          <span class="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent)]">
            <Smartphone size={19} aria-hidden="true" />
          </span>
          <div>
            <div class="flex flex-wrap items-center gap-2">
              <span class="text-base font-semibold text-[var(--ink)]">iOS · ARM64</span>
              <span class="rounded-full bg-[var(--bg-subtle)] px-2 py-0.5 text-[11px] font-medium text-[var(--ink-secondary)]">
                {isZh ? '侧载 / Xcode / TestFlight' : 'Sideload / Xcode / TestFlight'}
              </span>
            </div>
            <div class="font-metrology mt-1 text-xs text-[var(--ink-muted)]">
              {ipaAsset.fileName}{sizeText(ipaAsset.sizeBytes)}
            </div>
            <p class="mt-1.5 mb-0 text-xs text-[var(--ink-secondary)]">
              {isZh
                ? 'iOS 17–27 纯蓝牙直连（无需转接头），支持社区调音、只读 AI 与纯蓝牙无线升级。'
                : 'Pure Bluetooth on iOS 17–27 with no adapters needed, including Hub presets, read-only AI, and wireless OTA.'}
            </p>
          </div>
        </div>

        <div class="flex shrink-0 flex-wrap items-center gap-2">
          <SiteTactileButton
            href={ipaAsset.downloadUrl}
            target="_blank"
            rel="noopener noreferrer"
            variant="primary"
            size="md"
            iconMotion="download"
          >
            <ArrowDownToLine size={15} aria-hidden="true" />
            <span>{isZh ? '获取 IPA 包' : 'Download IPA'}</span>
          </SiteTactileButton>

          <SiteTactileButton
            href={PACKAGING_GUIDE_URL}
            target="_blank"
            rel="noopener noreferrer"
            variant="outline"
            size="md"
            iconMotion="external"
          >
            <span>{isZh ? '安装指南' : 'Setup Guide'}</span>
            <ArrowUpRight size={14} aria-hidden="true" />
          </SiteTactileButton>
        </div>
      </div>

    {:else}
      <div class="space-y-5">
        <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
          <div class="flex items-center gap-2 text-xs text-[var(--ink-secondary)]">
            <Terminal size={15} aria-hidden="true" class="text-[var(--accent)]" />
            <span class="font-semibold text-[var(--ink)]">mm3a-cli &amp; mm3a-daemon</span>
          </div>

          <SiteSpringSegment
            options={cliArchOptions}
            value={cliArch}
            onchange={(next) => {
              userPickedCliArch = true;
              cliArch = next;
            }}
            role="radiogroup"
            variant="accent"
            layout="grid"
            radius="10px"
            ariaLabel={isZh ? '选择命令行工具架构' : 'Select CLI architecture'}
            containerClass="w-full grid-cols-2 gap-1 rounded-[14px] border border-[var(--border)] bg-[var(--bg-subtle)] p-1 sm:inline-flex sm:w-auto sm:flex-nowrap"
            itemClass="whitespace-nowrap rounded-[10px] px-2.5 py-1.5 text-center text-xs font-medium sm:px-3"
          >
            {#snippet item(opt, active)}
              <span class={['relative z-10', active ? 'font-semibold text-[var(--on-accent)]' : 'text-[var(--ink-secondary)]']}>
                {opt.label}
              </span>
            {/snippet}
          </SiteSpringSegment>
        </div>

        <div class="flex flex-col justify-between gap-4 border-t border-[var(--border-subtle)] pt-5 sm:flex-row sm:items-center">
          <div>
            <div class="font-metrology text-sm font-semibold text-[var(--ink)]">
              {activeCliAsset.fileName}
            </div>
            <p class="mt-1 mb-0 text-xs text-[var(--ink-secondary)]">
              {isZh
                ? '独立命令行与本地守护服务，支持 --json 输出，可接入 Raycast、Stream Deck 与脚本。'
                : 'Standalone CLI & daemon with structured --json output for Raycast, Stream Deck, and scripts.'}
              {sizeText(activeCliAsset.sizeBytes)}
            </p>
          </div>

          <SiteTactileButton
            href={activeCliAsset.downloadUrl}
            target="_blank"
            rel="noopener noreferrer"
            variant="primary"
            size="md"
            iconMotion="download"
            className="shrink-0"
          >
            <ArrowDownToLine size={15} aria-hidden="true" />
            <span>{isZh ? '下载预编译包' : 'Download Binary'}</span>
          </SiteTactileButton>
        </div>

        <div class="grid grid-cols-1 gap-4 border-t border-[var(--border-subtle)] pt-4 md:grid-cols-2">
          <div class="flex items-end justify-between gap-2.5">
            <div class="min-w-0 flex-1">
              <div class="text-xs font-medium text-[var(--ink-muted)]">
                {isZh
                  ? 'Homebrew（macOS ARM64 / Linux x86_64）'
                  : 'Homebrew (macOS ARM64 / Linux x86_64)'}
              </div>
              {#if cliHomebrewSupported}
                <pre class="font-metrology mt-1 mb-0 overflow-x-auto text-xs text-[var(--ink)]"><code>{HOMEBREW_CLI_SNIPPET}</code></pre>
              {:else}
                <p class="mt-1 mb-0 text-xs leading-relaxed text-[var(--ink-secondary)]">
                  {cliArch === 'linux-arm64'
                    ? isZh
                      ? '当前 Homebrew Formula 仅提供 macOS ARM64 与 Linux x86_64 预编译包；Linux ARM64 请直接下载上方 tar.gz 或使用右侧 Cargo 安装。'
                      : 'The Homebrew formula currently publishes macOS ARM64 and Linux x86_64 only; on Linux ARM64, download the tar.gz above or install via Cargo.'
                    : isZh
                      ? 'Windows 请直接下载上方 zip 预编译包，或使用右侧 Cargo 源码安装。'
                      : 'On Windows, download the prebuilt zip above or install via Cargo.'}
                </p>
              {/if}
            </div>
            {#if cliHomebrewSupported}
              <SiteTactileButton
                variant="outline"
                size="sm"
                onclick={() => copySnippet(HOMEBREW_CLI_SNIPPET, 'cli-brew')}
                className="shrink-0"
              >
                {@render copyToggle(copiedBox === 'cli-brew', isZh ? '复制' : 'Copy')}
              </SiteTactileButton>
            {/if}
          </div>

          <div class="flex items-end justify-between gap-2.5 md:border-l md:border-[var(--border-subtle)] md:pl-4">
            <div class="min-w-0 flex-1">
              <div class="text-xs font-medium text-[var(--ink-muted)]">
                {isZh ? 'Cargo 源码安装（Rust 1.85+）' : 'Install via Cargo (Rust 1.85+)'}
              </div>
              <code class="font-metrology mt-1 block overflow-x-auto whitespace-nowrap text-xs text-[var(--ink)]">
                {CLI_SOURCE_SNIPPET}
              </code>
            </div>
            <SiteTactileButton
              variant="outline"
              size="sm"
              onclick={() => copySnippet(CLI_SOURCE_SNIPPET, 'cli-source')}
              className="shrink-0"
            >
              {@render copyToggle(copiedBox === 'cli-source', isZh ? '复制' : 'Copy')}
            </SiteTactileButton>
          </div>
        </div>
      </div>
    {/if}

    {#if isPreview && (activeTab === 'macos' || activeTab === 'windows' || activeTab === 'linux')}
      <p class="mt-4 border-t border-[var(--border-subtle)] pt-3.5 text-xs text-[var(--ink-muted)]">
        {isZh
          ? '预览版（vX.Y.Z-rc.N）基于 dev 分支构建，与正式版（vX.Y.Z）享有同等完整的应用自升级签名、Android 发布签名、SHA-256 校验与 Sigstore 构建溯源证明。桌面端可在「设置 → 应用更新」开启「接收预览版更新」。'
          : 'Preview builds (vX.Y.Z-rc.N) come from dev and carry the same complete app auto-update signing, Android release signing, SHA-256 checksums, and Sigstore build provenance as stable releases (vX.Y.Z). On desktop, enable "Receive preview updates" in Settings → Updates.'}
      </p>
    {/if}
  </div>
</div>
