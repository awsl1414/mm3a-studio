<script lang="ts">
import { BellOff, Bluetooth, Lightbulb, MoonStar, Palette, Power, Sparkles } from '@lucide/svelte';
import { INPUT_SOURCES } from '../lib/defaults';
import { studio } from '../lib/studio.svelte';
import StudioSwitch from './StudioSwitch.svelte';

const SWATCHES = ['#f8fafc', '#3b82f6', '#22c55e', '#ef4444', '#eab308', '#22d3ee', '#f59e0b'];

function handleBrightness(event: Event): void {
  const brightness = Number((event.currentTarget as HTMLInputElement).value);
  void studio.updateLed({ brightness, blackout: brightness === 0 });
}

function handleColorPick(event: Event): void {
  const colorHex = (event.currentTarget as HTMLInputElement).value;
  void studio.updateLed({ colorHex, followInputColor: false, blackout: false, enabled: true });
}

function handleSleepTimeout(event: Event): void {
  const timeoutMinutes = Number((event.currentTarget as HTMLInputElement).value);
  void studio.updateAutoSleep({ timeoutMinutes });
}
</script>

<div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
  <!-- WS2812B 24-bit LED Control -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-4">
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Lightbulb class="h-4 w-4 text-accent-amber" />
        <div>
          <h2 class="text-sm font-semibold text-studio-ink">面板指示灯 · 24-bit WS2812B</h2>
          <p class="text-xs text-studio-muted">支持 0–255 级无级调光、夜间熄屏与自定义 RGB 色相</p>
        </div>
      </div>

      <div
        class="h-7 w-7 rounded-full border border-studio-border transition-all"
        style={`background:${studio.effectiveLedHex}; box-shadow: ${
          studio.snapshot.led.blackout || !studio.snapshot.led.enabled
            ? 'none'
            : `0 0 14px ${studio.effectiveLedHex}`
        };`}
        title="实时灯珠预览"
      ></div>
    </div>

    <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3.5">
      <div class="flex items-center justify-between">
        <div>
          <p class="text-xs font-medium text-studio-ink">夜间一键熄屏 (Blackout)</p>
          <p class="text-[11px] text-studio-muted">保持音箱工作但完全关闭前置指示灯</p>
        </div>
        <StudioSwitch
          checked={studio.snapshot.led.blackout}
          label="夜间一键熄屏"
          onChange={(checked) => void studio.updateLed({ blackout: checked })}
        />
      </div>

      <div class="border-t border-studio-border-soft pt-3">
        <div class="mb-1.5 flex items-center justify-between text-xs">
          <span class="flex items-center gap-1.5 text-studio-muted">
            无级调光占空比
            {#if !studio.isCustomV2Full}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                需 v2-full
              </span>
            {/if}
          </span>
          <span class="font-mono text-studio-ink tabular-nums">
            {studio.snapshot.led.blackout ? 0 : studio.snapshot.led.brightness} / 255
          </span>
        </div>
        <input
          type="range"
          min="0"
          max="255"
          step="1"
          disabled={!studio.isCustomV2Full}
          value={studio.snapshot.led.blackout ? 0 : studio.snapshot.led.brightness}
          oninput={handleBrightness}
          aria-label="指示灯亮度"
          class="studio-fader w-full disabled:opacity-40"
        />
      </div>

      <div class="border-t border-studio-border-soft pt-3 space-y-2.5">
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-1.5 text-xs text-studio-ink">
            <Palette class="h-3.5 w-3.5 text-accent-cyan" />
            <span>跟随输入源默认灯色</span>
          </div>
          <StudioSwitch
            checked={studio.snapshot.led.followInputColor}
            disabled={!studio.isCustomV2Full}
            label="跟随输入源默认灯色"
            onChange={(checked) => void studio.updateLed({ followInputColor: checked })}
          />
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            {#each SWATCHES as hex (hex)}
              <button
                type="button"
                disabled={!studio.isCustomV2Full}
                onclick={() =>
                  studio.updateLed({
                    colorHex: hex,
                    followInputColor: false,
                    blackout: false,
                    enabled: true,
                  })}
                aria-label={`选择灯色 ${hex}`}
                class={`h-6 w-6 rounded-full border-2 transition-transform hover:scale-110 disabled:opacity-40 ${
                  !studio.snapshot.led.followInputColor && studio.snapshot.led.colorHex === hex
                    ? 'border-studio-ink scale-110'
                    : 'border-studio-border'
                }`}
                style={`background:${hex};`}
              ></button>
            {/each}
          </div>

          <label class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-xs text-studio-muted">
            <span>RGB</span>
            <input
              type="color"
              disabled={!studio.isCustomV2Full}
              value={studio.snapshot.led.colorHex}
              oninput={handleColorPick}
              class="h-4 w-5 cursor-pointer bg-transparent disabled:opacity-40"
            />
          </label>
        </div>
      </div>
    </div>
  </section>

  <!-- Auto-Sleep & Power / Boot / Bluetooth Labs -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 space-y-4">
    <div class="flex items-center gap-2">
      <MoonStar class="h-4 w-4 text-accent-cyan" />
      <div>
        <h2 class="text-sm font-semibold text-studio-ink">动态休眠、提示音与开机实验室</h2>
        <p class="text-xs text-studio-muted">无信号定时休眠、静音开机提示音与 LDAC / 多点连接策略</p>
      </div>
    </div>

    <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3.5">
      <div class="flex items-center justify-between">
        <div>
          <p class="text-xs font-medium text-studio-ink">无音频信号自动休眠</p>
          <p class="text-[11px] text-studio-muted">支持动态调节超时，避免原厂固定 20 分钟断流困扰</p>
        </div>
        <StudioSwitch
          checked={studio.snapshot.autoSleep.enabled}
          label="自动休眠开关"
          onChange={(checked) => void studio.updateAutoSleep({ enabled: checked })}
        />
      </div>

      <div>
        <div class="mb-1.5 flex items-center justify-between text-xs">
          <span class="text-studio-muted">休眠触发时长</span>
          <span class="font-mono text-accent-cyan tabular-nums">
            {studio.snapshot.autoSleep.enabled ? `${studio.snapshot.autoSleep.timeoutMinutes} 分钟` : '已禁用（常亮待机）'}
          </span>
        </div>
        <input
          type="range"
          min="5"
          max="120"
          step="5"
          disabled={!studio.snapshot.autoSleep.enabled || !studio.isCustomV2Full}
          value={studio.snapshot.autoSleep.timeoutMinutes}
          oninput={handleSleepTimeout}
          aria-label="休眠触发时长"
          class="studio-fader w-full disabled:opacity-40"
        />
      </div>
    </div>

    <div class="space-y-2.5">
      <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5">
        <div class="flex items-center gap-2.5">
          <BellOff class="h-4 w-4 text-accent-amber" />
          <div>
            <p class="text-xs font-medium text-studio-ink">静音开关机与切换提示音</p>
            <p class="text-[11px] text-studio-muted">关闭语音播报，深夜通电不扰人</p>
          </div>
        </div>
        <StudioSwitch
          checked={studio.snapshot.promptToneMuted}
          label="静音提示音"
          onChange={() => void studio.togglePromptToneMuted()}
        />
      </div>

      <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-3">
        <div class="mb-2 flex items-center gap-2 text-xs font-medium text-studio-ink">
          <Power class="h-3.5 w-3.5 text-accent-emerald" />
          <span>通电默认输入源 (NVRAM 持久化)</span>
        </div>
        <div class="flex flex-wrap gap-1.5">
          {#each INPUT_SOURCES as source (source.id)}
            <button
              type="button"
              onclick={() => studio.toggleBootInput(source.id)}
              class={`rounded-lg border px-2.5 py-1 text-xs transition-colors ${
                studio.snapshot.bootDefaultInput === source.id
                  ? 'border-accent-emerald/60 bg-accent-emerald/15 text-accent-emerald'
                  : 'border-studio-border bg-studio-bg text-studio-muted hover:text-studio-ink'
              }`}
            >
              {source.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
        <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3 py-2.5">
          <div class="flex items-center gap-2">
            <Bluetooth class="h-4 w-4 text-led-bt" />
            <div>
              <p class="text-xs font-medium text-studio-ink">LDAC 高码率</p>
              <p class="text-[10px] text-studio-muted">990 kbps · Labs</p>
            </div>
          </div>
          <StudioSwitch
            checked={studio.snapshot.ldacEnabled}
            label="LDAC 开关"
            onChange={() => studio.toggleLdac()}
          />
        </div>

        <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3 py-2.5">
          <div class="flex items-center gap-2">
            <Sparkles class="h-4 w-4 text-accent-cyan" />
            <div>
              <p class="text-xs font-medium text-studio-ink">蓝牙双设备多点</p>
              <p class="text-[10px] text-studio-muted">PC + 手机无缝切换</p>
            </div>
          </div>
          <StudioSwitch
            checked={studio.snapshot.multipointEnabled}
            label="蓝牙双设备多点"
            onChange={() => studio.toggleMultipoint()}
          />
        </div>
      </div>
    </div>
  </section>
</div>
