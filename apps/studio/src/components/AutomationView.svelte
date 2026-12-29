<script lang="ts">
import { AppWindow, Check, Copy, Keyboard, Settings2, TerminalSquare } from '@lucide/svelte';
import { INPUT_SOURCE_MAP } from '../lib/constants';
import { automationStore, i18nStore, themeStore } from '../lib/stores';
import StudioSwitch from './StudioSwitch.svelte';

const COPY_FEEDBACK_DURATION_MS = 1_600;

let copied = $state(false);
let m = $derived(i18nStore.m);

let hotkeyItems = $derived(
  automationStore.hotkeys.map((item) => ({
    ...item,
    actionLabel: m.automation.hotkeys.actions[item.actionKey],
  })),
);

let cliSnippet = $derived(
  `${m.automation.cli.snippetComment}
mm3a-cli device snapshot --json
mm3a-cli device set-source usb && mm3a-cli device set-volume 12
mm3a-cli protocol info --json`,
);

async function copyCliSnippet(): Promise<void> {
  if (typeof navigator !== 'undefined' && navigator.clipboard) {
    await navigator.clipboard.writeText(cliSnippet);
    copied = true;
    window.setTimeout(() => {
      copied = false;
    }, COPY_FEEDBACK_DURATION_MS);
  }
}
</script>

<div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex items-center gap-2">
      <Keyboard class="h-4 w-4 text-accent-amber" />
      <div>
        <h2 class="text-sm font-semibold text-studio-ink">{m.automation.hotkeys.title}</h2>
        <p class="text-xs text-studio-muted">{m.automation.hotkeys.subtitle}</p>
      </div>
    </div>

    <div class="space-y-2">
      {#each hotkeyItems as item (item.id)}
        <div class="flex items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5">
          <span class="text-xs font-medium text-studio-ink">{item.actionLabel}</span>
          <div class="flex items-center gap-3">
            <kbd class="rounded-md border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-accent-cyan">
              {item.shortcut}
            </kbd>
            <StudioSwitch
              checked={item.enabled}
              label={item.actionLabel}
              onChange={() => automationStore.toggleHotkey(item.id)}
            />
          </div>
        </div>
      {/each}
    </div>
  </section>

  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex items-center gap-2">
      <AppWindow class="h-4 w-4 text-accent-cyan" />
      <div>
        <h2 class="text-sm font-semibold text-studio-ink">{m.automation.scenes.title}</h2>
        <p class="text-xs text-studio-muted">{m.automation.scenes.subtitle}</p>
      </div>
    </div>

    <div class="space-y-2">
      {#each automationStore.sceneRules as rule (rule.id)}
        <div class="flex items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5">
          <div>
            <p class="text-xs font-semibold text-studio-ink">{rule.appName}</p>
            <p class="mt-0.5 font-mono text-[11px] text-studio-muted">
              {INPUT_SOURCE_MAP[rule.inputSource].shortLabel} · {m.common.eqPresets[rule.eqPreset].label}
              {rule.btGameMode ? ' · 60ms' : ''}
            </p>
          </div>
          <StudioSwitch
            checked={rule.enabled}
            label={m.automation.scenes.ruleAriaLabel(rule.appName)}
            onChange={() => automationStore.toggleSceneRule(rule.id)}
          />
        </div>
      {/each}
    </div>
  </section>

  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex items-center justify-between">
      <div class="flex items-center gap-2">
        <TerminalSquare class="h-4 w-4 text-accent-emerald" />
        <h3 class="text-sm font-semibold text-studio-ink">{m.automation.cli.title}</h3>
      </div>
      <button
        type="button"
        onclick={copyCliSnippet}
        class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-xs text-studio-muted hover:text-studio-ink"
      >
        {#if copied}
          <Check class="h-3.5 w-3.5 text-accent-emerald" />
          <span class="text-accent-emerald">{m.automation.cli.copiedButton}</span>
        {:else}
          <Copy class="h-3.5 w-3.5" />
          <span>{m.automation.cli.copyButton}</span>
        {/if}
      </button>
    </div>

    <pre class="overflow-x-auto rounded-xl border border-studio-border-soft bg-studio-bg p-3 font-mono text-xs leading-relaxed text-studio-ink">{cliSnippet}</pre>
  </section>

  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex items-center gap-2">
      <Settings2 class="h-4 w-4 text-accent-amber" />
      <h3 class="text-sm font-semibold text-studio-ink">{m.automation.trayAndStartup.title}</h3>
    </div>

    <div class="space-y-2.5">
      <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-3">
        <div>
          <p class="text-xs font-medium text-studio-ink">{m.automation.trayAndStartup.minimizeTitle}</p>
          <p class="text-[11px] text-studio-muted">{m.automation.trayAndStartup.minimizeDesc}</p>
        </div>
        <StudioSwitch
          checked={themeStore.minimizeToTray}
          label={m.automation.trayAndStartup.minimizeAriaLabel}
          onChange={(checked) => void themeStore.setMinimizeToTray(checked)}
        />
      </div>

      <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-3">
        <div>
          <p class="text-xs font-medium text-studio-ink">{m.automation.trayAndStartup.launchAtLoginTitle}</p>
          <p class="text-[11px] text-studio-muted">{m.automation.trayAndStartup.launchAtLoginDesc}</p>
        </div>
        <StudioSwitch
          checked={themeStore.launchAtLogin}
          label={m.automation.trayAndStartup.launchAtLoginAriaLabel}
          onChange={(checked) => themeStore.setLaunchAtLogin(checked)}
        />
      </div>
    </div>
  </section>
</div>
