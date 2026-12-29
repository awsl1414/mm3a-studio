<script lang="ts">
import { AppWindow, Check, Copy, Keyboard, Settings2, TerminalSquare } from '@lucide/svelte';
import { INPUT_SOURCE_MAP } from '../lib/defaults';
import { studio } from '../lib/studio.svelte';
import StudioSwitch from './StudioSwitch.svelte';

let copied = $state(false);

const CLI_SNIPPET = `# 通过 mm3a-cli 快速脚本联动（支持 macOS / Windows / Linux）
mm3a-cli status --json
mm3a-cli input set usb && mm3a-cli volume set 68
mm3a-cli eq apply desk_boundary --led-blackout`;

async function copyCliSnippet(): Promise<void> {
  if (typeof navigator !== 'undefined' && navigator.clipboard) {
    await navigator.clipboard.writeText(CLI_SNIPPET);
    copied = true;
    window.setTimeout(() => {
      copied = false;
    }, 1600);
  }
}
</script>

<div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
  <!-- Global Hotkeys -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex items-center gap-2">
      <Keyboard class="h-4 w-4 text-accent-amber" />
      <div>
        <h2 class="text-sm font-semibold text-studio-ink">全局快捷键绑定</h2>
        <p class="text-xs text-studio-muted">后台最小化至系统托盘时仍可零延迟触发</p>
      </div>
    </div>

    <div class="space-y-2">
      {#each studio.hotkeys as item (item.id)}
        <div class="flex items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5">
          <span class="text-xs font-medium text-studio-ink">{item.action}</span>
          <div class="flex items-center gap-3">
            <kbd class="rounded-md border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[11px] text-accent-cyan">
              {item.shortcut}
            </kbd>
            <StudioSwitch
              checked={item.enabled}
              label={item.action}
              onChange={() => studio.toggleHotkey(item.id)}
            />
          </div>
        </div>
      {/each}
    </div>
  </section>

  <!-- Foreground-App Scene Rules -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex items-center gap-2">
      <AppWindow class="h-4 w-4 text-accent-cyan" />
      <div>
        <h2 class="text-sm font-semibold text-studio-ink">前台应用自动场景联动</h2>
        <p class="text-xs text-studio-muted">检测到宿主软件或游戏切换焦点时自动套用预设</p>
      </div>
    </div>

    <div class="space-y-2">
      {#each studio.sceneRules as rule (rule.id)}
        <div class="flex items-center justify-between gap-2 rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5">
          <div>
            <p class="text-xs font-semibold text-studio-ink">{rule.appName}</p>
            <p class="mt-0.5 font-mono text-[11px] text-studio-muted">
              {INPUT_SOURCE_MAP[rule.inputSource].shortLabel} · {rule.eqPreset}
              {rule.btGameMode ? ' · 60ms' : ''}
            </p>
          </div>
          <StudioSwitch
            checked={rule.enabled}
            label={`场景规则 ${rule.appName}`}
            onChange={() => studio.toggleSceneRule(rule.id)}
          />
        </div>
      {/each}
    </div>
  </section>

  <!-- mm3a-cli Integration Snippet -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex items-center justify-between">
      <div class="flex items-center gap-2">
        <TerminalSquare class="h-4 w-4 text-accent-emerald" />
        <h3 class="text-sm font-semibold text-studio-ink">mm3a-cli 自动化脚本片段</h3>
      </div>
      <button
        type="button"
        onclick={copyCliSnippet}
        class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-xs text-studio-muted hover:text-studio-ink"
      >
        {#if copied}
          <Check class="h-3.5 w-3.5 text-accent-emerald" />
          <span class="text-accent-emerald">已复制</span>
        {:else}
          <Copy class="h-3.5 w-3.5" />
          <span>复制命令</span>
        {/if}
      </button>
    </div>

    <pre class="overflow-x-auto rounded-xl border border-studio-border-soft bg-studio-bg p-3 font-mono text-xs leading-relaxed text-studio-ink">{CLI_SNIPPET}</pre>
  </section>

  <!-- Tray & Autostart Preferences -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-3">
    <div class="flex items-center gap-2">
      <Settings2 class="h-4 w-4 text-accent-amber" />
      <h3 class="text-sm font-semibold text-studio-ink">系统托盘与开机自启</h3>
    </div>

    <div class="space-y-2.5">
      <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-3">
        <div>
          <p class="text-xs font-medium text-studio-ink">关闭主窗口时驻留系统托盘</p>
          <p class="text-[11px] text-studio-muted">左键点击托盘图标即刻弹出 340×460 快捷控制面板</p>
        </div>
        <StudioSwitch
          checked={studio.minimizeToTray}
          label="关闭主窗口时驻留系统托盘"
          onChange={(checked) => (studio.minimizeToTray = checked)}
        />
      </div>

      <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-3">
        <div>
          <p class="text-xs font-medium text-studio-ink">随系统登录静默启动</p>
          <p class="text-[11px] text-studio-muted">桌面端（macOS / Windows / Linux）后台自动连接 MM3A</p>
        </div>
        <StudioSwitch
          checked={studio.autostartEnabled}
          label="开机静默启动"
          onChange={(checked) => (studio.autostartEnabled = checked)}
        />
      </div>
    </div>
  </section>
</div>
