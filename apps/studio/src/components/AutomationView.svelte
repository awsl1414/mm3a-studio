<script lang="ts">
import {
  Activity,
  AppWindow,
  Check,
  Copy,
  Info,
  Keyboard,
  Play,
  RefreshCw,
  TerminalSquare,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { INPUT_SOURCE_MAP } from '../lib/constants';
import { automationStore, deviceStore, i18nStore, themeStore } from '../lib/stores';
import StudioSwitch from './StudioSwitch.svelte';
import { PageContainer, SectionCard, SettingRow, StatusBanner } from './ui';

const COPY_FEEDBACK_DURATION_MS = 1_600;

let copied = $state(false);
let copiedActionKey = $state<string | null>(null);
let testProcessName = $state('');
let copyTimer: ReturnType<typeof setTimeout> | null = null;
let cliCopyTimer: ReturnType<typeof setTimeout> | null = null;

let m = $derived(i18nStore.m);
let runtimeStatus = $derived(automationStore.runtimeStatus);
let isWaylandFallback = $derived(runtimeStatus.shortcutBackend === 'wayland_portal_fallback');
let cliMappingByAction = $derived(
  new Map(runtimeStatus.recommendedCliCommands.map((item) => [item.actionKey, item.cliCommand])),
);

onMount(() => {
  return () => {
    if (copyTimer) {
      clearTimeout(copyTimer);
      copyTimer = null;
    }
    if (cliCopyTimer) {
      clearTimeout(cliCopyTimer);
      cliCopyTimer = null;
    }
  };
});

let hotkeyItems = $derived(
  automationStore.hotkeys.map((item) => ({
    ...item,
    actionLabel: m.automation.hotkeys.actions[item.actionKey],
    cliCommand: cliMappingByAction.get(item.actionKey) ?? null,
  })),
);

let statusBadge = $derived(
  runtimeStatus.shortcutBackend === 'wayland_portal_fallback'
    ? m.automation.status.waylandFallbackBadge
    : runtimeStatus.shortcutBackend === 'unsupported_mobile'
      ? m.automation.status.mobileBadge
      : m.automation.status.nativeActiveBadge,
);

let cliSnippet = $derived(
  `${m.automation.cli.snippetComment}
mm3a-cli device snapshot --json
mm3a-cli device set-volume --delta +1
mm3a-cli device mute --toggle
mm3a-cli device set-source usb`,
);

async function copyCliSnippet(): Promise<void> {
  if (typeof navigator === 'undefined' || !navigator.clipboard) return;
  try {
    await navigator.clipboard.writeText(cliSnippet);
    copied = true;
    if (copyTimer) {
      clearTimeout(copyTimer);
    }
    copyTimer = setTimeout(() => {
      copied = false;
      copyTimer = null;
    }, COPY_FEEDBACK_DURATION_MS);
  } catch (err) {
    deviceStore.lastError = {
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Clipboard write failed',
      recoverable: true,
    };
  }
}

async function copySingleCliCommand(actionKey: string, cmd: string): Promise<void> {
  if (typeof navigator === 'undefined' || !navigator.clipboard) return;
  try {
    await navigator.clipboard.writeText(cmd);
    copiedActionKey = actionKey;
    if (cliCopyTimer) {
      clearTimeout(cliCopyTimer);
    }
    cliCopyTimer = setTimeout(() => {
      copiedActionKey = null;
      cliCopyTimer = null;
    }, COPY_FEEDBACK_DURATION_MS);
  } catch (err) {
    deviceStore.lastError = {
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Clipboard write failed',
      recoverable: true,
    };
  }
}

async function handleSimulateForeground(): Promise<void> {
  const trimmed = testProcessName.trim();
  if (!trimmed) return;
  await automationStore.evaluateForegroundApp(trimmed);
}
</script>

<PageContainer>
  <StatusBanner variant={isWaylandFallback ? 'warning' : 'info'} compact>
    {#snippet icon()}
      {#if isWaylandFallback}
        <Info class="mt-0.5 h-4 w-4 text-accent-amber" />
      {:else}
        <Activity class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/if}
    {/snippet}

    <div class="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
      <div class="space-y-1">
        <div class="flex flex-wrap items-center gap-2">
          <p class="font-semibold text-studio-ink">
            {isWaylandFallback
              ? m.automation.status.waylandBannerTitle
              : m.automation.status.activeBannerTitle}
          </p>
          <span
            class={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
              isWaylandFallback
                ? 'border border-accent-amber/40 bg-accent-amber/12 text-accent-amber'
                : 'border border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan'
            }`}
          >
            {statusBadge}
          </span>
        </div>
        <p class="leading-relaxed text-studio-muted">
          {isWaylandFallback
            ? m.automation.status.waylandBannerBody
            : m.automation.status.activeBannerBody(runtimeStatus.registeredHotkeyCount)}
        </p>
        {#if deviceStore.powerLifecycle}
          <p class="font-mono text-[11px] text-studio-subtle tabular-nums">
            {m.automation.status.powerRecoveryLabel(
              deviceStore.powerLifecycle.wakeSettleMs,
              deviceStore.powerLifecycle.wakeCount,
            )}
          </p>
        {/if}
      </div>

      <div class="shrink-0 font-mono text-[11px] text-studio-muted">
        {runtimeStatus.lastTriggeredAppName
          ? m.automation.status.lastTriggered(runtimeStatus.lastTriggeredAppName)
          : m.automation.status.noSceneTriggeredYet}
      </div>
    </div>
  </StatusBanner>

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <SectionCard
      headingLevel="h2"
      title={m.automation.hotkeys.title}
      subtitle={m.automation.hotkeys.subtitle}
      class="lg:col-span-7"
    >
      {#snippet icon()}
        <Keyboard class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      <div class="space-y-2">
        {#each hotkeyItems as item (item.id)}
          <div
            data-ui-primitive="setting-row"
            class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-surface px-3 py-2 sm:flex-nowrap"
          >
            <p class="min-w-0 flex-1 truncate text-xs font-medium text-studio-ink" title={item.actionLabel}>
              {item.actionLabel}
            </p>
            <div class="flex shrink-0 items-center gap-1.5">
              <kbd class="shrink-0 whitespace-nowrap rounded-md border border-studio-border bg-studio-bg px-1.5 py-0.5 font-mono text-[10.5px] text-accent-cyan">
                {item.shortcut}
              </kbd>
              <button
                type="button"
                onclick={() => void automationStore.triggerHotkey(item.actionKey)}
                class="studio-btn-secondary studio-focus-ring inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-md border border-studio-border bg-studio-bg px-2 py-0.5 text-[11px] text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
              >
                <Play class="h-3 w-3 shrink-0 text-accent-amber" />
                <span>{m.automation.hotkeys.triggerNowButton}</span>
              </button>
              {#if isWaylandFallback && item.cliCommand}
                <button
                  type="button"
                  onclick={() => void copySingleCliCommand(item.actionKey, item.cliCommand ?? '')}
                  class="studio-focus-ring inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-md border border-accent-cyan/40 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan hover:bg-accent-cyan/20"
                >
                  {#if copiedActionKey === item.actionKey}
                    <Check class="h-3 w-3 shrink-0" />
                    <span>{m.automation.hotkeys.copiedCliButton}</span>
                  {:else}
                    <Copy class="h-3 w-3 shrink-0" />
                    <span>{m.automation.hotkeys.copyCliButton}</span>
                  {/if}
                </button>
              {/if}
              <StudioSwitch
                checked={item.enabled}
                disabled={automationStore.syncing}
                label={item.actionLabel}
                onChange={() => void automationStore.toggleHotkey(item.id)}
              />
            </div>
          </div>
        {/each}
      </div>
    </SectionCard>

    <SectionCard
      headingLevel="h2"
      title={m.automation.scenes.title}
      subtitle={m.automation.scenes.subtitle}
      class="lg:col-span-5"
    >
      {#snippet icon()}
        <AppWindow class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}

      {#if runtimeStatus.foregroundMonitorMode === 'wayland_limited'}
        <p class="rounded-xl border border-accent-amber/35 bg-accent-amber/8 px-3 py-2 text-[11px] leading-relaxed text-studio-muted">
          {m.automation.status.waylandFocusLimitedHint}
        </p>
      {/if}

      <div class="space-y-2">
        {#each automationStore.sceneRules as rule (rule.id)}
          <SettingRow
            title={rule.appName}
            description={`${rule.processHint} · ${INPUT_SOURCE_MAP[rule.inputSource].shortLabel} · ${m.common.eqPresets[rule.eqPreset].label}${rule.btGameMode ? ' · 60ms' : ''}`}
          >
            {#snippet badge()}
              {#if runtimeStatus.activeSceneRuleId === rule.id}
                <span class="rounded border border-accent-emerald/45 bg-accent-emerald/15 px-1.5 py-0.5 text-[10px] font-medium text-accent-emerald">
                  {m.automation.scenes.activeRuleBadge}
                </span>
              {/if}
            {/snippet}
            {#snippet control()}
              <StudioSwitch
                checked={rule.enabled}
                disabled={automationStore.syncing}
                label={m.automation.scenes.ruleAriaLabel(rule.appName)}
                onChange={() => void automationStore.toggleSceneRule(rule.id)}
              />
            {/snippet}
          </SettingRow>
        {/each}
      </div>

      <div class="flex flex-wrap items-center gap-2 border-t border-studio-border-soft pt-3">
        <input
          type="text"
          bind:value={testProcessName}
          onkeydown={(e) => {
            if (e.key === 'Enter') void handleSimulateForeground();
          }}
          placeholder={m.automation.scenes.testProcessPlaceholder}
          class="min-w-[180px] flex-1 rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
        />
        <button
          type="button"
          disabled={!testProcessName.trim()}
          onclick={() => void handleSimulateForeground()}
          class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-accent-cyan/45 bg-accent-cyan/12 px-3 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
        >
          <Play class="h-3.5 w-3.5" />
          <span>{m.automation.scenes.testProcessButton}</span>
        </button>
      </div>
    </SectionCard>

    <SectionCard title={m.automation.cli.title} class="lg:col-span-12">
      {#snippet icon()}
        <TerminalSquare class="mt-0.5 h-4 w-4 text-accent-emerald" />
      {/snippet}

      {#snippet headerRight()}
        <button
          type="button"
          onclick={() => void copyCliSnippet()}
          class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-xs text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
        >
          {#if copied}
            <Check class="h-3.5 w-3.5 text-accent-emerald" />
            <span class="text-accent-emerald">{m.automation.cli.copiedButton}</span>
          {:else}
            <Copy class="h-3.5 w-3.5" />
            <span>{m.automation.cli.copyButton}</span>
          {/if}
        </button>
      {/snippet}

      <div class="grid grid-cols-1 gap-3 lg:grid-cols-12">
        <pre class="overflow-x-auto rounded-xl border border-studio-border-soft bg-studio-bg p-3.5 font-mono text-xs leading-relaxed text-studio-ink lg:col-span-7">{cliSnippet}</pre>

        <div class="flex flex-col justify-center lg:col-span-5">
          <SettingRow
            title={m.automation.trayAndStartup.autoReconnectTitle}
            description={m.automation.trayAndStartup.autoReconnectDesc}
          >
            {#snippet icon()}
              <RefreshCw class="h-4 w-4 text-accent-cyan" />
            {/snippet}
            {#snippet control()}
              <StudioSwitch
                checked={themeStore.autoReconnectOnWake}
                label={m.automation.trayAndStartup.autoReconnectAriaLabel}
                onChange={(checked) => themeStore.setAutoReconnectOnWake(checked)}
              />
            {/snippet}
          </SettingRow>
        </div>
      </div>
    </SectionCard>
  </div>
</PageContainer>
