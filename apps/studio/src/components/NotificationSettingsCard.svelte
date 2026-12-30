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
import { deviceStore, i18nStore, themeStore } from '../lib/stores';
import { normalizeCommandError } from '../lib/transport';
import type { NotificationCategoryPreferencesDto, NotificationPermission } from '../lib/types';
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

type FeedbackState =
  | { kind: 'sent' }
  | { kind: 'permission_denied' }
  | { kind: 'unsupported' }
  | { kind: 'cooldown' }
  | { kind: 'disabled' }
  | { kind: 'plugin_error'; detail: string }
  | null;

let permission = $state<NotificationPermission>('prompt');
let checkingPermission = $state(false);
let requestingPermission = $state(false);
let sendingTest = $state(false);
let feedback = $state<FeedbackState>(null);

let m = $derived(i18nStore.m);
let copy = $derived(m.settings.notifications);
let prefs = $derived(themeStore.notifications);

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
    case 'plugin_error':
      return copy.testFeedback.pluginError(feedback.detail);
  }
});

let feedbackIsError = $derived(feedback !== null && feedback.kind !== 'sent');

async function refreshPermission(): Promise<void> {
  const transport = deviceStore.getTransport();
  if (!transport) {
    permission = 'unsupported';
    return;
  }
  checkingPermission = true;
  try {
    permission = await transport.getNotificationPermission();
  } catch (err) {
    const normalized = normalizeCommandError(err);
    permission = 'unsupported';
    feedback = {
      kind: 'plugin_error',
      detail: formatCommandError(normalized, m, i18nStore.locale),
    };
  } finally {
    checkingPermission = false;
  }
}

async function handleAuthorize(): Promise<void> {
  const transport = deviceStore.getTransport();
  if (!transport) {
    permission = 'unsupported';
    feedback = { kind: 'unsupported' };
    return;
  }
  requestingPermission = true;
  feedback = null;
  try {
    const next = await transport.requestNotificationPermission();
    permission = next;
    if (next === 'denied') {
      feedback = { kind: 'permission_denied' };
    } else if (next === 'unsupported') {
      feedback = { kind: 'unsupported' };
    }
  } catch (err) {
    const normalized = normalizeCommandError(err);
    feedback = {
      kind: 'plugin_error',
      detail: formatCommandError(normalized, m, i18nStore.locale),
    };
  } finally {
    requestingPermission = false;
  }
}

async function handleSendTest(): Promise<void> {
  const transport = deviceStore.getTransport();
  if (!transport) {
    permission = 'unsupported';
    feedback = { kind: 'unsupported' };
    return;
  }
  sendingTest = true;
  feedback = null;
  try {
    const result = await transport.sendSystemNotification({
      category: 'test',
      title: copy.testNotificationTitle,
      body: copy.testNotificationBody,
      dedupeKey: 'settings-test-notification',
      cooldownMs: 1_500,
    });
    permission = result.permission;
    if (result.sent) {
      feedback = { kind: 'sent' };
      return;
    }
    switch (result.skipReason) {
      case 'permissionDenied':
        feedback = { kind: 'permission_denied' };
        break;
      case 'unsupported':
        feedback = { kind: 'unsupported' };
        break;
      case 'cooldownSuppressed':
        feedback = { kind: 'cooldown' };
        break;
      case 'disabledByUser':
      case 'categoryDisabled':
        feedback = { kind: 'disabled' };
        break;
      default:
        feedback = {
          kind: 'plugin_error',
          detail: result.errorMessage ?? result.skipReason ?? 'unknown',
        };
        break;
    }
  } catch (err) {
    const normalized = normalizeCommandError(err);
    feedback = {
      kind: 'plugin_error',
      detail: formatCommandError(normalized, m, i18nStore.locale),
    };
  } finally {
    sendingTest = false;
  }
}

onMount(() => {
  void refreshPermission();
});
</script>

<SectionCard title={copy.title} subtitle={copy.subtitle}>
  {#snippet icon()}
    <div
      class="flex h-9 w-9 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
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
      class={`inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[10px] font-semibold ${permissionBadgeClass}`}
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
      class="inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted transition-colors hover:text-studio-ink disabled:cursor-not-allowed disabled:opacity-45"
    >
      <RefreshCw class={`h-3.5 w-3.5 ${checkingPermission ? 'animate-spin' : ''}`} />
      <span>{copy.refreshPermissionButton}</span>
    </button>

    {#if permission === 'granted'}
      <button
        type="button"
        disabled={sendingTest}
        onclick={() => void handleSendTest()}
        class="inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-55"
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
        class="inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-55"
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

  <p
    class={`rounded-xl border px-3 py-2 text-xs leading-relaxed ${
      permission === 'denied'
        ? 'border-accent-rose/45 bg-accent-rose/10 text-studio-ink'
        : 'border-studio-border-soft bg-studio-bg/75 text-studio-muted'
    }`}
  >
    {copy.permissionHints[permission]}
  </p>

  {#if feedback && feedbackMessage}
    <div
      role={feedbackIsError ? 'alert' : 'status'}
      data-testid="notification-feedback-banner"
      class={`flex items-start gap-2 rounded-xl border px-3 py-2 text-xs leading-snug ${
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
    {#each CATEGORY_ORDER as key (key)}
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
