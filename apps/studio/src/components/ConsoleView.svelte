<script lang="ts">
import {
  ArrowLeftRight,
  AudioLines,
  Gamepad2,
  SlidersHorizontal,
  Volume2,
  VolumeX,
  Waves,
} from '@lucide/svelte';
import { EQ_PRESETS, INPUT_SOURCES } from '../lib/defaults';
import { studio } from '../lib/studio.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import VuMeter from './VuMeter.svelte';

function handleVolumeInput(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  void studio.setMasterVolume(Number(target.value));
}

function handleBalanceInput(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  void studio.setLrBalance(Number(target.value));
}
</script>

<div class="space-y-4">
  <!-- 5-Source Hardware Selector -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-studio-ink">输入源矩阵 · 5 路硬件切换</h2>
        <p class="text-xs text-studio-muted">面板 LED 色标实时同步：蓝 BT / 白 USB / 绿 AUX / 红光纤 / 黄同轴</p>
      </div>
      <span class="rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1 font-mono text-xs text-studio-muted">
        当前：{studio.activeInputMeta.shortLabel} ({studio.activeInputMeta.ledName})
      </span>
    </div>

    <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-3 lg:grid-cols-5">
      {#each INPUT_SOURCES as source (source.id)}
        <button
          type="button"
          onclick={() => studio.setInputSource(source.id)}
          class={`group flex flex-col items-start rounded-xl border p-3 text-left transition-all ${
            studio.snapshot.inputSource === source.id
              ? 'border-accent-amber/70 bg-accent-amber/10 shadow-[0_0_20px_rgba(245,158,11,0.12)]'
              : 'border-studio-border bg-studio-surface hover:border-studio-muted/50 hover:bg-studio-elevated/60'
          }`}
        >
          <div class="mb-2 flex w-full items-center justify-between">
            <span class={`h-2.5 w-2.5 rounded-full ${source.ledDotClass}`}></span>
            <span class="font-mono text-[10px] text-studio-subtle">{source.ledName}</span>
          </div>
          <span class="text-sm font-semibold text-studio-ink">{source.label}</span>
          <span class="mt-0.5 text-[11px] leading-snug text-studio-muted line-clamp-1">
            {source.description}
          </span>
        </button>
      {/each}
    </div>
  </section>

  <!-- Master Gain + Precision Balance + Quick Switches -->
  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 lg:col-span-7">
      <div class="mb-4 flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Volume2 class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">主输出增益与声像校准</h3>
        </div>
        <button
          type="button"
          onclick={() => studio.toggleMute()}
          class={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors ${
            studio.snapshot.muted
              ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
              : 'border-studio-border bg-studio-surface text-studio-ink hover:bg-studio-elevated'
          }`}
        >
          {#if studio.snapshot.muted}
            <VolumeX class="h-3.5 w-3.5" />
            <span>已静音 · 点击恢复</span>
          {:else}
            <Volume2 class="h-3.5 w-3.5" />
            <span>一键静音</span>
          {/if}
        </button>
      </div>

      <div class="mb-5 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4">
        <div class="mb-2 flex items-baseline justify-between">
          <span class="text-xs text-studio-muted">主音量 (ACM8625S 双功放同步)</span>
          <div class="flex items-baseline gap-2 font-mono tabular-nums">
            <span class="text-2xl font-bold text-studio-ink">
              {studio.snapshot.muted ? 'MUTE' : `${studio.snapshot.masterVolume}%`}
            </span>
            <span class="text-xs text-accent-amber">
              {studio.snapshot.volumeDb.toFixed(1)} dB
            </span>
          </div>
        </div>
        <input
          type="range"
          min="0"
          max="100"
          step="1"
          value={studio.snapshot.masterVolume}
          oninput={handleVolumeInput}
          aria-label="主音量"
          class="studio-fader w-full"
        />
        <div class="mt-1.5 flex justify-between font-mono text-[10px] text-studio-subtle tabular-nums">
          <span>-60.0 dB</span>
          <span>-30.0 dB</span>
          <span>-12.0 dB</span>
          <span>0.0 dB</span>
        </div>
      </div>

      <!-- 0.05 dB L/R Balance + Mono Downmix -->
      <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4">
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <SlidersHorizontal class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-medium text-studio-ink">左右精细平衡 (0.05 dB 步进)</span>
            {#if !studio.isCustomV2Full}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                需 v2-full
              </span>
            {/if}
          </div>
          <div class="flex items-center gap-2 font-mono text-xs tabular-nums">
            <span class="text-accent-cyan">
              {studio.snapshot.lrBalanceDb === 0
                ? '居中 0.00 dB'
                : `${studio.snapshot.lrBalanceDb > 0 ? 'R +' : 'L '}${studio.snapshot.lrBalanceDb.toFixed(2)} dB`}
            </span>
            {#if studio.snapshot.lrBalanceDb !== 0}
              <button
                type="button"
                onclick={() => studio.setLrBalance(0)}
                class="rounded border border-studio-border px-1.5 py-0.5 text-[10px] text-studio-muted hover:text-studio-ink"
              >
                归零
              </button>
            {/if}
          </div>
        </div>

        <input
          type="range"
          min="-6"
          max="6"
          step="0.05"
          disabled={!studio.isCustomV2Full}
          value={studio.snapshot.lrBalanceDb}
          oninput={handleBalanceInput}
          aria-label="左右精细平衡"
          class="studio-fader w-full disabled:opacity-40"
        />

        <div class="flex items-center justify-between border-t border-studio-border-soft pt-3">
          <div>
            <p class="text-xs font-medium text-studio-ink">单声道监听缩混 (Mono Downmix)</p>
            <p class="text-[11px] text-studio-muted">快速核对相位抵消与中置结像</p>
          </div>
          <StudioSwitch
            checked={studio.snapshot.monoDownmix}
            disabled={!studio.isCustomV2Full}
            label="单声道缩混"
            onChange={() => void studio.toggleMonoDownmix()}
          />
        </div>
      </div>
    </section>

    <!-- Quick Mode Controls -->
    <section class="flex flex-col justify-between gap-4 rounded-2xl border border-studio-border bg-studio-panel p-4 lg:col-span-5">
      <div class="space-y-3">
        <div class="flex items-center gap-2">
          <AudioLines class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">快捷声学与链路开关</h3>
        </div>

        <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-3">
          <div class="flex items-center gap-2.5">
            <ArrowLeftRight class="h-4 w-4 text-accent-cyan" />
            <div>
              <p class="text-xs font-medium text-studio-ink">左右声道互换 (L/R Swap)</p>
              <p class="text-[11px] text-studio-muted">主箱摆放在桌面左侧时一键翻转</p>
            </div>
          </div>
          <StudioSwitch
            checked={studio.snapshot.lrReverse}
            label="左右声道互换"
            onChange={() => void studio.toggleLrReverse()}
          />
        </div>

        <div class="flex items-center justify-between rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-3">
          <div class="flex items-center gap-2.5">
            <Gamepad2 class="h-4 w-4 text-accent-amber" />
            <div>
              <p class="text-xs font-medium text-studio-ink">60ms 蓝牙游戏低延迟</p>
              <p class="text-[11px] text-studio-muted">降低无线链路缓冲，音画同步</p>
            </div>
          </div>
          <StudioSwitch
            checked={studio.snapshot.btGameMode}
            label="60ms 蓝牙游戏模式"
            onChange={() => void studio.toggleBtGameMode()}
          />
        </div>
      </div>

      <!-- Quick EQ Mode Switcher -->
      <div class="rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3.5">
        <div class="mb-2.5 flex items-center justify-between">
          <div class="flex items-center gap-1.5">
            <Waves class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-semibold text-studio-ink">快捷 EQ 模式</span>
          </div>
          <button
            type="button"
            onclick={() => (studio.activeSection = 'eq_community')}
            class="text-[11px] text-accent-amber hover:underline"
          >
            打开 8 段 PEQ →
          </button>
        </div>

        <div class="flex flex-wrap gap-1.5">
          {#each EQ_PRESETS as preset (preset.id)}
            <button
              type="button"
              onclick={() => studio.setEqPreset(preset.id)}
              class={`rounded-lg border px-2.5 py-1.5 text-xs font-medium transition-colors ${
                studio.snapshot.eqPreset === preset.id
                  ? 'border-accent-cyan/70 bg-accent-cyan/15 text-accent-cyan'
                  : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
              }`}
            >
              {preset.label}
            </button>
          {/each}
        </div>
      </div>
    </section>
  </div>

  <!-- Real-time Stereo VU Meter -->
  <VuMeter />
</div>
