<script lang="ts">
import {
  AlertCircle,
  Bell,
  BellOff,
  CheckCircle2,
  Loader2,
  RefreshCw,
  Send,
  ShieldAlert,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { formatCommandError } from '../lib/i18n';
import { deviceStore, notificationsStore, themeStore } from '../lib/stores';
import type { NotificationCategoryPreferencesDto } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import StudioSwitch from './StudioSwitch.svelte';
import { SectionCard, SettingRow } from './ui';

type CategoryKey = keyof NotificationCategoryPreferencesDto;

const CATEGORY_ORDER: readonly CategoryKey[] = [
  'deviceEvents',
  'otaEvents',
  'automationAndPower',
  'careGreetings',
  'trayHints',
];

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let copy = $derived(m.settings.notifications);
let prefs = $derived(themeStore.notifications);
let visibleCategories = $derived.by(() => {
  const platform = deviceStore.extendedPlatform;
  return CATEGORY_ORDER.filter((key) => {
    switch (key) {
      case 'deviceEvents':
      case 'otaEvents':
        return true;
      case 'automationAndPower':
        return platform.supportsGlobalShortcuts;
      case 'careGreetings':
        return platform.supportsDesktopMascot;
      case 'trayHints':
        return platform.supportsTray;
      default:
        return false;
    }
  });
});
let permission = $derived(notificationsStore.permission);
let checkingPermission = $derived(notificationsStore.checkingPermission);
let requestingPermission = $derived(notificationsStore.requestingPermission);
let sendingTest = $derived(notificationsStore.sendingTest);
let feedback = $derived(notificationsStore.feedback);

let permissionBadgeClass = $derived.by(() => {
  switch (permission) {
    case 'granted':
      return 'border-accent-emerald/50 bg-accent-emerald/15 text-accent-emerald';
    case 'denied':
      return 'border-accent-rose/55 bg-accent-rose/12 text-accent-rose';
    case 'prompt':
      return 'border-accent-amber/55 bg-accent-amber/15 text-accent-amber';
    case 'unsupported':
      return 'border-studio-border bg-studio-bg text-studio-muted';
  }
});

let feedbackMessage = $derived.by(() => {
  if (!feedback) return null;
  switch (feedback.kind) {
    case 'sent':
      return copy.testFeedback.sent;
    case 'permission_denied':
      return copy.testFeedback.permissionDenied;
    case 'unsupported':
      return copy.testFeedback.unsupported;
    case 'cooldown':
      return copy.testFeedback.cooldownSuppressed;
    case 'disabled':
      return copy.testFeedback.disabled;
    case 'plugin_error': {
      const detail = feedback.error
        ? formatCommandError(feedback.error, m, viewI18n.locale)
        : (feedback.rawDetail ?? 'unknown');
      return copy.testFeedback.pluginError(detail);
    }
  }
});

let feedbackIsError = $derived(feedback !== null && feedback.kind !== 'sent');

function refreshPermission(): Promise<void> {
  return notificationsStore.refreshPermission().then(() => undefined);
}

function handleAuthorize(): Promise<void> {
  return notificationsStore.requestPermission().then(() => undefined);
}

function handleSendTest(): Promise<void> {
  return notificationsStore
    .sendTestNotification(copy.testNotificationTitle, copy.testNotificationBody)
    .then(() => undefined);
}

onMount(() => {
  // 直接发起异步权限探测，避免经由 requestAnimationFrame 在后台/非焦点 WKWebView 中被节流卡住。
  void refreshPermission();
});
</script>

<SectionCard title={copy.title}>
  {#snippet icon()}
    <div
      class="flex h-9 w-9 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
    >
      {#if prefs.enabled}
        <Bell class="h-4 w-4" />
      {:else}
        <BellOff class="h-4 w-4" />
      {/if}
    </div>
  {/snippet}

  {#snippet titleBadge()}
    <span
      data-testid="notification-permission-badge"
      data-permission={permission}
      class={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[10px] font-semibold ${permissionBadgeClass}`}
    >
      {#if permission === 'granted'}
        <CheckCircle2 class="h-3 w-3" />
      {:else if permission === 'denied'}
        <ShieldAlert class="h-3 w-3" />
      {:else}
        <Bell class="h-3 w-3" />
      {/if}
      <span>{copy.permissionLabel}: {copy.permissionStates[permission]}</span>
    </span>
  {/snippet}

  {#snippet headerRight()}
    <button
      type="button"
      disabled={checkingPermission || requestingPermission || sendingTest}
      onclick={() => void refreshPermission()}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      <RefreshCw class={`h-3.5 w-3.5 ${checkingPermission ? 'animate-spin' : ''}`} />
      <span>{copy.refreshPermissionButton}</span>
    </button>

    {#if permission === 'granted'}
      <button
        type="button"
        disabled={sendingTest}
        onclick={() => void handleSendTest()}
        class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
      >
        {#if sendingTest}
          <Loader2 class="h-3.5 w-3.5 animate-spin" />
          <span>{copy.sendingTestButton}</span>
        {:else}
          <Send class="h-3.5 w-3.5" />
          <span>{copy.sendTestButton}</span>
        {/if}
      </button>
    {:else if permission !== 'unsupported'}
      <button
        type="button"
        disabled={requestingPermission}
        onclick={() => void handleAuthorize()}
        class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
      >
        {#if requestingPermission}
          <Loader2 class="h-3.5 w-3.5 animate-spin" />
          <span>{copy.authorizingButton}</span>
        {:else}
          <Bell class="h-3.5 w-3.5" />
          <span>{copy.authorizeButton}</span>
        {/if}
      </button>
    {/if}
  {/snippet}

  {#if permission !== 'granted'}
    <p
      class={`rounded-[var(--studio-radius-inner)] border px-3 py-2 text-xs leading-relaxed ${
        permission === 'denied'
          ? 'border-accent-rose/45 bg-accent-rose/10 text-studio-ink'
          : 'border-[var(--studio-card-border-soft)] bg-studio-bg/75 text-studio-muted'
      }`}
    >
      {copy.permissionHints[permission]}
    </p>
  {/if}

  {#if feedback && feedbackMessage}
    <div
      role={feedbackIsError ? 'alert' : 'status'}
      data-testid="notification-feedback-banner"
      class={`flex items-start gap-2 rounded-[var(--studio-radius-inner)] border px-3 py-2 text-xs leading-snug ${
        feedbackIsError
          ? 'border-accent-rose/55 bg-accent-rose/12 text-studio-ink'
          : 'border-accent-emerald/45 bg-accent-emerald/12 text-accent-emerald'
      }`}
    >
      {#if feedbackIsError}
        <AlertCircle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-rose" />
      {:else}
        <CheckCircle2 class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-emerald" />
      {/if}
      <p class="break-words">{feedbackMessage}</p>
    </div>
  {/if}

  <SettingRow title={copy.masterToggleTitle} description={copy.masterToggleDesc}>
    {#snippet control()}
      <StudioSwitch
        checked={prefs.enabled}
        label={copy.masterToggleAriaLabel}
        onChange={(checked) => themeStore.setNotificationsEnabled(checked)}
      />
    {/snippet}
  </SettingRow>

  <div class="space-y-2">
    <p class="px-1 text-[11px] font-medium text-studio-subtle">{copy.categoriesHeading}</p>
    {#each visibleCategories as key (key)}
      <SettingRow
        surface="subtle"
        title={copy.categories[key].title}
        description={copy.categories[key].desc}
      >
        {#snippet control()}
          <StudioSwitch
            checked={prefs.categories[key]}
            disabled={!prefs.enabled}
            label={copy.categories[key].ariaLabel}
            onChange={(checked) => themeStore.setNotificationCategory(key, checked)}
          />
        {/snippet}
      </SettingRow>
    {/each}
  </div>
</SectionCard>
