<script lang="ts">
import { AppWindow, Check, Copy, Info, Keyboard, Play, TerminalSquare } from '@lucide/svelte';
import { onMount } from 'svelte';
import { getVolumeStepDeltas, resolveMasterVolumeMax } from '../lib/constants';
import { automationStore, deviceStore } from '../lib/stores';
import type { HotkeyActionKey } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import ContextualGuideSlot from './onboarding/ContextualGuideSlot.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import {
  DisclosureSection,
  InfoTip,
  PageContainer,
  SectionCard,
  SettingRow,
  StatusBanner,
} from './ui';

const COPY_FEEDBACK_DURATION_MS = 1_600;

let copied = $state(false);
let copiedActionKey = $state<string | null>(null);
let testProcessName = $state('');
let copyTimer: ReturnType<typeof setTimeout> | null = null;
let cliCopyTimer: ReturnType<typeof setTimeout> | null = null;

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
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

let maxVolume = $derived(resolveMasterVolumeMax(deviceStore.snapshot.masterVolumeMax));
let largeVolumeStep = $derived(Math.max(...getVolumeStepDeltas(maxVolume, false)));

function resolveHotkeyLabel(actionKey: HotkeyActionKey): string {
  if (actionKey === 'volumeStepDown2') return m.automation.hotkeys.volumeStepDown(largeVolumeStep);
  if (actionKey === 'volumeStepDown1') return m.automation.hotkeys.volumeStepDown(1);
  if (actionKey === 'volumeStepUp1') return m.automation.hotkeys.volumeStepUp(1);
  if (actionKey === 'volumeStepUp2') return m.automation.hotkeys.volumeStepUp(largeVolumeStep);
  return m.automation.hotkeys.actions[actionKey];
}

function resolveHotkeyCliCommand(actionKey: HotkeyActionKey): string | null {
  const fromHost = cliMappingByAction.get(actionKey) ?? null;
  if (!fromHost) return null;
  if (actionKey === 'volumeStepDown2') {
    return `mm3a-cli device set-volume --delta -${largeVolumeStep}`;
  }
  if (actionKey === 'volumeStepUp2') {
    return `mm3a-cli device set-volume --delta +${largeVolumeStep}`;
  }
  return fromHost;
}

let hotkeyItems = $derived(
  automationStore.hotkeys.map((item) => ({
    ...item,
    actionLabel: resolveHotkeyLabel(item.actionKey),
    cliCommand: resolveHotkeyCliCommand(item.actionKey),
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
    deviceStore.reportError({
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Clipboard write failed',
      recoverable: true,
    });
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
    deviceStore.reportError({
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Clipboard write failed',
      recoverable: true,
    });
  }
}

async function handleSimulateForeground(): Promise<void> {
  const trimmed = testProcessName.trim();
  if (!trimmed || automationStore.evaluating || deviceStore.isOtaLocked) return;
  await automationStore.evaluateForegroundApp(trimmed);
}
</script>

<PageContainer>
  <!-- 极简单行状态栏（仅 Wayland 会话才展开琥珀警告条） -->
  {#if isWaylandFallback}
    <StatusBanner variant="warning" compact title={m.automation.status.waylandBannerTitle}>
      {#snippet icon()}
        <Info class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}
      <p>{m.automation.status.waylandBannerBody}</p>
    </StatusBanner>
  {:else}
    <div
      data-testid="automation-status-strip"
      class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-panel px-4 py-2.5 text-xs"
    >
      <div class="flex flex-wrap items-center gap-2">
        <span class="h-2 w-2 shrink-0 rounded-full bg-accent-emerald"></span>
        <span class="font-medium text-studio-ink">{statusBadge}</span>
        <span class="text-studio-muted">
          · {m.automation.status.activeBannerBody(runtimeStatus.registeredHotkeyCount)}
        </span>
      </div>
      <span class="font-mono text-[11px] text-studio-subtle">
        {runtimeStatus.lastTriggeredAppName
          ? m.automation.status.lastTriggered(runtimeStatus.lastTriggeredAppName)
          : m.automation.status.noSceneTriggeredYet}
      </span>
    </div>
  {/if}

  <ContextualGuideSlot view="automation" hasViewBanner={isWaylandFallback} />

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12 lg:items-start">
    <SectionCard headingLevel="h2" title={m.automation.hotkeys.title} class="lg:col-span-7">
      {#snippet icon()}
        <Keyboard class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      <div class="space-y-1.5">
        {#each hotkeyItems as item (item.id)}
          <div
            data-ui-primitive="setting-row"
            class="flex flex-wrap items-center justify-between gap-2 rounded-[var(--studio-radius-inner)] border border-transparent bg-studio-surface px-3 py-2 sm:flex-nowrap"
          >
            <p class="min-w-0 flex-1 truncate text-xs font-medium text-studio-ink" title={item.actionLabel}>
              {item.actionLabel}
            </p>
            <div class="flex shrink-0 items-center gap-1.5">
              <kbd class="shrink-0 whitespace-nowrap rounded-[6px] border border-[var(--studio-card-border)] bg-studio-bg px-1.5 py-0.5 font-mono text-[10.5px] text-accent-cyan">
                {item.shortcut}
              </kbd>
              <button
                type="button"
                data-testid="hotkey-trigger-btn"
                disabled={deviceStore.isOtaLocked && item.actionKey !== 'openTray'}
                title={m.automation.hotkeys.triggerNowButton}
                aria-label={`${m.automation.hotkeys.triggerNowButton}: ${item.actionLabel}`}
                onclick={() =>
                  void automationStore.triggerHotkey(item.actionKey, {
                    isOtaLocked: deviceStore.isOtaLocked,
                    maxVolume,
                  })}
                class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-full border border-[var(--studio-card-border)] bg-studio-bg text-accent-amber hover:border-studio-muted/45 hover:bg-studio-elevated"
              >
                <Play class="h-3 w-3 shrink-0" />
              </button>
              {#if isWaylandFallback && item.cliCommand}
                <button
                  type="button"
                  onclick={() => void copySingleCliCommand(item.actionKey, item.cliCommand ?? '')}
                  class="studio-focus-ring inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full border border-accent-cyan/40 bg-accent-cyan/10 px-2.5 py-0.5 text-[10px] font-medium text-accent-cyan hover:bg-accent-cyan/20"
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
      {#snippet titleBadge()}
        <InfoTip text={m.automation.scenes.backgroundHint} title={m.automation.scenes.title} />
      {/snippet}

      {#if runtimeStatus.foregroundMonitorMode === 'wayland_limited'}
        <p class="rounded-[var(--studio-radius-inner)] border border-accent-amber/35 bg-accent-amber/8 px-3 py-2 text-[11px] leading-relaxed text-studio-muted">
          {m.automation.status.waylandFocusLimitedHint}
        </p>
      {/if}

      <div class="space-y-2">
        {#each automationStore.sceneRules as rule (rule.id)}
          <SettingRow
            title={rule.appName}
            description={`${rule.processHint} · ${m.common.inputs[rule.inputSource].label} · ${m.common.eqPresets[rule.eqPreset].label}${rule.btGameMode ? ' · 60ms' : ''}`}
          >
            {#snippet badge()}
              {#if runtimeStatus.activeSceneRuleId === rule.id}
                <span class="rounded-full border border-accent-emerald/45 bg-accent-emerald/15 px-2 py-0.5 text-[10px] font-medium text-accent-emerald">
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
          class="min-w-[160px] flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-1.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
        />
        <button
          type="button"
          data-testid="scene-test-btn"
          disabled={!testProcessName.trim() || automationStore.evaluating || deviceStore.isOtaLocked}
          onclick={() => void handleSimulateForeground()}
          class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-accent-cyan/45 bg-accent-cyan/12 px-3.5 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
        >
          <Play class="h-3.5 w-3.5" />
          <span>{m.automation.scenes.testProcessButton}</span>
        </button>
      </div>
    </SectionCard>

    <div class="lg:col-span-12">
      <DisclosureSection
        title={m.automation.cli.title}
        summary={m.automation.cli.summary}
        testId="automation-cli-disclosure"
      >
        {#snippet icon()}
          <TerminalSquare class="h-4 w-4 text-accent-emerald" />
        {/snippet}

        {#snippet headerRight()}
          <button
            type="button"
            onclick={() => void copyCliSnippet()}
            class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-xs text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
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

        <pre class="overflow-x-auto rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg p-3.5 font-mono text-xs leading-relaxed text-studio-ink">{cliSnippet}</pre>
      </DisclosureSection>
    </div>
  </div>
</PageContainer>
