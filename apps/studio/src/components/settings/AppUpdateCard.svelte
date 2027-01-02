<script lang="ts">
import {
  AlertCircle,
  Check,
  CheckCircle2,
  Copy,
  Download,
  ExternalLink,
  Loader2,
  Package,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  Sparkles,
} from '@lucide/svelte';
import { onDestroy } from 'svelte';
import { APP_UPDATE_CONSTANTS } from '../../lib/constants';
import { formatCommandError } from '../../lib/i18n';
import { deviceStore, updaterStore } from '../../lib/stores';
import { isPackageManagerInstallSource } from '../../lib/stores/updater.svelte';
import { useViewI18n } from '../../lib/view-active-context';
import StudioSwitch from '../StudioSwitch.svelte';
import { SectionCard, SettingRow, StatusBanner } from '../ui';

const COPY_RESET_MS = 1_600;

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let copy = $derived(m.settings.appUpdate);

let status = $derived(updaterStore.status);
let result = $derived(updaterStore.checkResult);
let prefs = $derived(updaterStore.preferences);
let isOtaBlocked = $derived(updaterStore.isOtaBlocked);
let isMobile = $derived(deviceStore.extendedPlatform.isMobile);
let isAndroid = $derived(deviceStore.extendedPlatform.os === 'android');
let packageManagerSource = $derived(
  isPackageManagerInstallSource(result?.installSource) ? result.installSource : null,
);
let packageManagerInfo = $derived(
  packageManagerSource ? copy.packageManagers[packageManagerSource] : null,
);
let packageManagerCommand = $derived(updaterStore.packageManagerCommand);

let copiedCommand = $state(false);
let copyTimer: ReturnType<typeof setTimeout> | null = null;

onDestroy(() => {
  if (copyTimer) {
    clearTimeout(copyTimer);
    copyTimer = null;
  }
});

let statusBadge = $derived.by(() => {
  switch (status) {
    case 'checking':
      return {
        label: copy.statusBadges.checking,
        className: 'border-accent-cyan/45 bg-accent-cyan/12 text-accent-cyan',
      };
    case 'available':
      return {
        label: updaterStore.isSkippedVersion
          ? copy.statusBadges.skipped
          : copy.statusBadges.available,
        className: updaterStore.isSkippedVersion
          ? 'border-studio-border bg-studio-bg text-studio-muted'
          : 'border-accent-amber/55 bg-accent-amber/15 text-accent-amber',
      };
    case 'downloading':
      return {
        label: copy.statusBadges.downloading,
        className: 'border-accent-cyan/50 bg-accent-cyan/15 text-accent-cyan',
      };
    case 'ready_to_restart':
      return {
        label: copy.statusBadges.readyToRestart,
        className: 'border-accent-emerald/50 bg-accent-emerald/15 text-accent-emerald',
      };
    case 'up_to_date':
      return {
        label: copy.statusBadges.upToDate,
        className: 'border-accent-emerald/45 bg-accent-emerald/12 text-accent-emerald',
      };
    case 'error':
      return {
        label: copy.statusBadges.error,
        className: 'border-accent-rose/55 bg-accent-rose/12 text-accent-rose',
      };
    default:
      return {
        label: copy.statusBadges.idle,
        className: 'border-studio-border bg-studio-bg text-studio-muted',
      };
  }
});

let errorMessage = $derived.by(() => {
  if (!updaterStore.lastError) return null;
  return formatCommandError(updaterStore.lastError, m, viewI18n.locale);
});

let progressSummary = $derived.by(() => {
  const pct = updaterStore.progressPercent;
  const downloadedMb = (updaterStore.downloadedBytes / (1024 * 1024)).toFixed(1);
  if (updaterStore.progressStage === 'verifying') {
    return copy.progress.verifying;
  }
  if (updaterStore.progressStage === 'installing') {
    return copy.progress.installing;
  }
  if (updaterStore.totalBytes && updaterStore.totalBytes > 0) {
    const totalMb = (updaterStore.totalBytes / (1024 * 1024)).toFixed(1);
    return copy.progress.downloadingWithTotal(downloadedMb, totalMb, pct ?? 0);
  }
  return copy.progress.downloadingUnknownTotal(downloadedMb);
});

let formattedNotes = $derived.by(() => {
  const raw = result?.releaseNotes?.trim();
  if (!raw) return null;
  return raw.length > 480 ? `${raw.slice(0, 480).trimEnd()}…` : raw;
});

function handleCheck(): void {
  void updaterStore.checkForUpdates();
}

function handleInstall(): void {
  void updaterStore.installUpdate(false);
}

function handleRestart(): void {
  void updaterStore.restartToApply();
}

function handleOpenUrl(url: string): void {
  void updaterStore.openExternalUrl(url);
}

async function handleCopyCommand(): Promise<void> {
  if (!packageManagerCommand || typeof navigator === 'undefined' || !navigator.clipboard) return;
  try {
    await navigator.clipboard.writeText(packageManagerCommand);
    copiedCommand = true;
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => {
      copiedCommand = false;
      copyTimer = null;
    }, COPY_RESET_MS);
  } catch (err) {
    deviceStore.reportError({
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Clipboard write failed',
      recoverable: true,
    });
  }
}
</script>

<div data-settings-card="app_update" class="contents">
  <SectionCard title={copy.title}>
    {#snippet icon()}
      <div
        class="flex h-9 w-9 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-amber/35 bg-accent-amber/10 text-accent-amber"
      >
        <Sparkles class="h-4 w-4" />
      </div>
    {/snippet}

    {#snippet titleBadge()}
      <span
        data-testid="app-update-version-badge"
        class="inline-flex items-center rounded-full border border-studio-border bg-studio-bg px-2.5 py-0.5 font-mono text-[10px] font-semibold text-studio-muted"
      >
        v{updaterStore.currentVersion}
      </span>
      <span
        data-testid="app-update-status-badge"
        data-update-status={status}
        class={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[10px] font-semibold ${statusBadge.className}`}
      >
        {#if status === 'up_to_date' || status === 'ready_to_restart'}
          <CheckCircle2 class="h-3 w-3" />
        {:else if status === 'error'}
          <AlertCircle class="h-3 w-3" />
        {:else if status === 'checking' || status === 'downloading'}
          <Loader2 class="h-3 w-3 animate-spin" />
        {/if}
        <span>{statusBadge.label}</span>
      </span>
      {#if packageManagerInfo}
        <span
          data-testid="app-update-install-source-badge"
          data-install-source={packageManagerSource}
          class="inline-flex items-center gap-1 rounded-full border border-accent-cyan/35 bg-accent-cyan/10 px-2.5 py-0.5 text-[10px] font-semibold text-accent-cyan"
        >
          <Package class="h-3 w-3" />
          <span>{packageManagerInfo.badge}</span>
        </span>
      {/if}
    {/snippet}

    {#snippet headerRight()}
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          data-testid="app-update-releases-link-btn"
          onclick={() => handleOpenUrl(APP_UPDATE_CONSTANTS.RELEASES_URL)}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1 rounded-full border border-transparent px-2.5 py-1.5 text-xs font-medium text-studio-muted hover:text-accent-cyan"
        >
          <ExternalLink class="h-3.5 w-3.5" />
          <span>{copy.openReleasesLinkLabel}</span>
        </button>

        <button
          type="button"
          data-testid="app-update-check-btn"
          disabled={updaterStore.isBusy}
          onclick={handleCheck}
          class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          <RefreshCw class={`h-3.5 w-3.5 ${status === 'checking' ? 'animate-spin' : ''}`} />
          <span>{status === 'checking' ? copy.checkingButton : copy.checkButton}</span>
        </button>
      </div>
    {/snippet}

    {#if isOtaBlocked}
      <StatusBanner variant="warning" compact title={copy.otaBlockedTitle}>
        {#snippet icon()}
          <ShieldAlert class="mt-0.5 h-4 w-4 text-accent-amber" />
        {/snippet}
        {copy.otaBlockedDesc}
      </StatusBanner>
    {/if}

    {#if errorMessage}
      <StatusBanner variant="danger" compact role="alert" title={copy.errorTitle}>
        {#snippet icon()}
          <AlertCircle class="mt-0.5 h-4 w-4 text-accent-rose" />
        {/snippet}
        <p data-testid="app-update-error-text" class="break-words">{errorMessage}</p>
      </StatusBanner>
    {/if}

    {#if status === 'downloading'}
      <div
        data-testid="app-update-progress"
        class="space-y-2 rounded-[var(--studio-radius-inner)] border border-accent-cyan/35 bg-accent-cyan/8 p-3"
      >
        <div class="flex items-center justify-between gap-2 text-xs">
          <span class="font-medium text-studio-ink">{progressSummary}</span>
          {#if updaterStore.progressPercent !== null}
            <span class="font-mono font-semibold tabular-nums text-accent-cyan">
              {updaterStore.progressPercent}%
            </span>
          {/if}
        </div>
        <div class="h-1.5 w-full overflow-hidden rounded-full bg-studio-bg">
          <div
            class="h-full rounded-full bg-accent-cyan transition-[width] duration-200"
            style={`width:${updaterStore.progressPercent ?? 12}%`}
          ></div>
        </div>
      </div>
    {:else if status === 'ready_to_restart'}
      <StatusBanner
        variant="info"
        compact
        title={copy.readyTitle(updaterStore.installedVersion ?? result?.latestVersion ?? '')}
      >
        {#snippet icon()}
          <CheckCircle2 class="mt-0.5 h-4 w-4 text-accent-emerald" />
        {/snippet}
        {copy.readyDesc}
        {#snippet action()}
          <button
            type="button"
            data-testid="app-update-restart-btn"
            disabled={isOtaBlocked}
            onclick={handleRestart}
            class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
          >
            <RotateCcw class="h-3.5 w-3.5" />
            <span>{copy.restartButton}</span>
          </button>
        {/snippet}
      </StatusBanner>
    {:else if result?.updateAvailable && result.latestVersion}
      <div
        data-testid="app-update-available-panel"
        class="space-y-3 rounded-[var(--studio-radius-inner)] border border-accent-amber/40 bg-accent-amber/8 p-3.5"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-sm font-semibold text-studio-ink">
              {copy.newVersionHeading(result.latestVersion)}
            </span>
            {#if result.isPrerelease}
              <span
                class="rounded-full border border-accent-amber/45 bg-accent-amber/15 px-2 py-0.5 text-[10px] font-semibold text-accent-amber"
              >
                {copy.prereleaseBadge}
              </span>
            {/if}
          </div>
          {#if result.publishedAt}
            <span class="font-mono text-[11px] text-studio-muted">
              {result.publishedAt.slice(0, 10)}
            </span>
          {/if}
        </div>

        {#if formattedNotes}
          <p class="whitespace-pre-line text-xs leading-relaxed text-studio-muted">
            {formattedNotes}
          </p>
        {/if}

        {#if packageManagerInfo}
          <p data-testid="app-update-pkg-hint" class="text-xs leading-relaxed text-studio-muted">
            {copy.packageManagerUpdateHint(packageManagerInfo.name)}
          </p>

          {#if packageManagerCommand}
            <div
              data-testid="app-update-pkg-command-box"
              class="space-y-1.5 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-bg/80 p-2.5"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="text-[11px] font-medium text-studio-muted">
                  {copy.packageManagerCommandLabel}
                </span>
                <button
                  type="button"
                  data-testid="app-update-copy-command-btn"
                  onclick={() => void handleCopyCommand()}
                  class="studio-btn-secondary studio-focus-ring inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-ink hover:bg-studio-elevated"
                >
                  {#if copiedCommand}
                    <Check class="h-3 w-3 text-accent-emerald" />
                    <span class="text-accent-emerald">{copy.copiedCommandButton}</span>
                  {:else}
                    <Copy class="h-3 w-3" />
                    <span>{copy.copyCommandButton}</span>
                  {/if}
                </button>
              </div>
              <pre
                data-testid="app-update-pkg-command-text"
                class="overflow-x-auto rounded-[6px] border border-[var(--studio-card-border-soft)] bg-studio-surface px-2.5 py-2 font-mono text-[11px] leading-relaxed text-studio-ink"
              >{packageManagerCommand}</pre>
            </div>
          {/if}
        {:else if !result.canAutoInstall}
          <p class="text-xs leading-relaxed text-studio-muted">
            {isMobile ? copy.mobileManualHint : copy.manualFallbackHint}
          </p>
        {/if}

        <div class="flex flex-wrap items-center gap-2">
          {#if result.canAutoInstall && !isMobile && !packageManagerInfo}
            <button
              type="button"
              data-testid="app-update-install-btn"
              disabled={isOtaBlocked || updaterStore.isBusy}
              onclick={handleInstall}
              class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
            >
              <Download class="h-3.5 w-3.5" />
              <span>{copy.installButton}</span>
            </button>
          {:else if isAndroid && result.androidApkUrl && !packageManagerInfo}
            <button
              type="button"
              data-testid="app-update-download-apk-btn"
              disabled={isOtaBlocked}
              onclick={() => {
                if (!isOtaBlocked && result.androidApkUrl) handleOpenUrl(result.androidApkUrl);
              }}
              class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
            >
              <Download class="h-3.5 w-3.5" />
              <span>{copy.downloadApkButton}</span>
            </button>
          {/if}

          <button
            type="button"
            data-testid="app-update-open-release-btn"
            onclick={() => handleOpenUrl(result.releaseUrl)}
            class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink"
          >
            <ExternalLink class="h-3.5 w-3.5" />
            <span>{copy.openReleaseButton}</span>
          </button>

          {#if !updaterStore.isSkippedVersion}
            <button
              type="button"
              data-testid="app-update-skip-btn"
              disabled={updaterStore.updatingPreferences}
              onclick={() => void updaterStore.skipCurrentVersion()}
              class="studio-btn-secondary studio-focus-ring rounded-full border border-transparent px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
            >
              {copy.skipVersionButton}
            </button>
          {/if}
        </div>
      </div>
    {:else if status === 'up_to_date'}
      <p data-testid="app-update-up-to-date-text" class="px-1 text-xs text-studio-muted">
        {packageManagerInfo
          ? copy.packageManagerUpToDateDesc(updaterStore.currentVersion, packageManagerInfo.name)
          : copy.upToDateDesc(updaterStore.currentVersion)}
      </p>
    {/if}

    <div class="grid grid-cols-1 gap-2 lg:grid-cols-2">
      <SettingRow
        surface="subtle"
        title={copy.autoCheckTitle}
        description={copy.autoCheckDesc}
      >
        {#snippet control()}
          <StudioSwitch
            checked={prefs.autoCheckOnStartup}
            disabled={updaterStore.updatingPreferences}
            label={copy.autoCheckAriaLabel}
            onChange={(checked) => void updaterStore.updatePreferences({ autoCheckOnStartup: checked })}
          />
        {/snippet}
      </SettingRow>

      <SettingRow
        surface="subtle"
        title={copy.includePrereleasesTitle}
        description={copy.includePrereleasesDesc}
      >
        {#snippet control()}
          <StudioSwitch
            checked={prefs.includePrereleases}
            disabled={updaterStore.updatingPreferences}
            label={copy.includePrereleasesAriaLabel}
            onChange={(checked) =>
              void updaterStore.updatePreferences({ includePrereleases: checked })}
          />
        {/snippet}
      </SettingRow>
    </div>

    {#if prefs.skippedVersion}
      <div
        class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 px-3.5 py-2 text-xs text-studio-muted"
      >
        <span>{copy.skippedNotice(prefs.skippedVersion)}</span>
        <button
          type="button"
          data-testid="app-update-clear-skip-btn"
          disabled={updaterStore.updatingPreferences}
          onclick={() => void updaterStore.clearSkippedVersion()}
          class="studio-focus-ring rounded-full px-2.5 py-0.5 text-xs font-medium text-accent-cyan hover:underline"
        >
          {copy.clearSkipButton}
        </button>
      </div>
    {/if}
  </SectionCard>
</div>
