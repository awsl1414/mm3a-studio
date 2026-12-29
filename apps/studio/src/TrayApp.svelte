<script lang="ts">
import {
  ArrowLeftRight,
  ExternalLink,
  Gamepad2,
  Lightbulb,
  MoonStar,
  Volume2,
  VolumeX,
} from '@lucide/svelte';
import BrandMark from './components/BrandMark.svelte';
import FirmwareBadge from './components/FirmwareBadge.svelte';
import { EQ_PRESETS, INPUT_SOURCES } from './lib/defaults';
import { studio } from './lib/studio.svelte';

$effect(() => {
  void studio.init();
  return () => {
    studio.destroy();
  };
});

function handleVolumeInput(event: Event): void {
  const target = event.currentTarget as HTMLInputElement;
  void studio.setMasterVolume(Number(target.value));
}

let ledLit = $derived(studio.snapshot.led.enabled && !studio.snapshot.led.blackout);
</script>

<div class="flex h-screen w-screen items-center justify-center bg-transparent p-1.5">
  <div
    class="flex h-full w-full max-w-[340px] max-h-[460px] flex-col justify-between overflow-hidden rounded-2xl border border-studio-border bg-studio-surface/96 p-3.5 text-studio-ink shadow-2xl backdrop-blur-xl"
  >
    <!-- Status Header + Dual-Track Firmware Pill -->
    <header class="flex items-center justify-between gap-2 border-b border-studio-border-soft pb-2.5">
      <div class="flex items-center gap-2 min-w-0">
        <BrandMark size={26} ledHex={studio.effectiveLedHex} />
        <div class="min-w-0">
          <div class="flex items-center gap-1.5">
            <span class="truncate text-xs font-bold text-studio-ink">MM3A</span>
            <span class="h-1.5 w-1.5 rounded-full bg-accent-emerald"></span>
          </div>
          <p class="truncate font-mono text-[10px] text-studio-muted tabular-nums">
            {studio.snapshot.stream.transport} · {studio.snapshot.stream.bitDepth}b/{studio.snapshot.stream.sampleRateKhz}kHz
          </p>
        </div>
      </div>

      <FirmwareBadge compact />
    </header>

    <!-- 5-Input Quick Grid -->
    <section class="py-2.5">
      <div class="mb-1.5 flex items-center justify-between text-[10px] text-studio-subtle">
        <span>输入源切换</span>
        <span class="font-mono text-studio-muted">{studio.activeInputMeta.label}</span>
      </div>
      <div class="grid grid-cols-5 gap-1.5">
        {#each INPUT_SOURCES as source (source.id)}
          <button
            type="button"
            onclick={() => studio.setInputSource(source.id)}
            class={`flex flex-col items-center gap-1 rounded-xl border py-2 transition-all ${
              studio.snapshot.inputSource === source.id
                ? 'border-accent-amber/70 bg-accent-amber/15 text-studio-ink'
                : 'border-studio-border bg-studio-bg/75 text-studio-muted hover:text-studio-ink'
            }`}
          >
            <span class={`h-2 w-2 rounded-full ${source.ledDotClass}`}></span>
            <span class="font-mono text-[10px] font-semibold">{source.shortLabel}</span>
          </button>
        {/each}
      </div>
    </section>

    <!-- Volume Slider + Mute Button -->
    <section class="rounded-xl border border-studio-border-soft bg-studio-bg/80 p-2.5">
      <div class="mb-2 flex items-center justify-between">
        <button
          type="button"
          onclick={() => studio.toggleMute()}
          class={`inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-medium transition-colors ${
            studio.snapshot.muted
              ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
              : 'border-studio-border bg-studio-surface text-studio-ink hover:bg-studio-elevated'
          }`}
        >
          {#if studio.snapshot.muted}
            <VolumeX class="h-3.5 w-3.5" />
            <span>已静音</span>
          {:else}
            <Volume2 class="h-3.5 w-3.5 text-accent-amber" />
            <span>主音量</span>
          {/if}
        </button>

        <div class="font-mono text-xs tabular-nums">
          <span class="font-bold text-studio-ink">{studio.snapshot.masterVolume}%</span>
          <span class="ml-1 text-[10px] text-accent-amber">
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
        aria-label="托盘主音量滑块"
        class="studio-fader w-full"
      />
    </section>

    <!-- 4 Quick Hardware Toggles -->
    <section class="grid grid-cols-2 gap-1.5 py-2.5">
      <button
        type="button"
        onclick={() => studio.toggleLrReverse()}
        class={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium transition-colors ${
          studio.snapshot.lrReverse
            ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
            : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
        }`}
      >
        <span class="inline-flex items-center gap-1.5">
          <ArrowLeftRight class="h-3.5 w-3.5" />
          左右互换
        </span>
        <span class="font-mono text-[10px]">{studio.snapshot.lrReverse ? 'ON' : 'OFF'}</span>
      </button>

      <button
        type="button"
        onclick={() => studio.updateAutoSleep({ enabled: !studio.snapshot.autoSleep.enabled })}
        class={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium transition-colors ${
          studio.snapshot.autoSleep.enabled
            ? 'border-accent-emerald/60 bg-accent-emerald/15 text-accent-emerald'
            : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
        }`}
      >
        <span class="inline-flex items-center gap-1.5">
          <MoonStar class="h-3.5 w-3.5" />
          自动休眠
        </span>
        <span class="font-mono text-[10px]">
          {studio.snapshot.autoSleep.enabled ? `${studio.snapshot.autoSleep.timeoutMinutes}m` : 'OFF'}
        </span>
      </button>

      <button
        type="button"
        onclick={() => studio.updateLed({ blackout: ledLit })}
        class={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium transition-colors ${
          ledLit
            ? 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber'
            : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
        }`}
      >
        <span class="inline-flex items-center gap-1.5">
          <Lightbulb class="h-3.5 w-3.5" />
          指示灯
        </span>
        <span class="font-mono text-[10px]">{ledLit ? 'ON' : '熄屏'}</span>
      </button>

      <button
        type="button"
        onclick={() => studio.toggleBtGameMode()}
        class={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-[11px] font-medium transition-colors ${
          studio.snapshot.btGameMode
            ? 'border-accent-cyan/60 bg-accent-cyan/15 text-accent-cyan'
            : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
        }`}
      >
        <span class="inline-flex items-center gap-1.5">
          <Gamepad2 class="h-3.5 w-3.5" />
          60ms 游戏
        </span>
        <span class="font-mono text-[10px]">{studio.snapshot.btGameMode ? 'ON' : 'OFF'}</span>
      </button>
    </section>

    <!-- EQ Mode Pills -->
    <section class="pb-2.5">
      <div class="mb-1.5 text-[10px] text-studio-subtle">EQ 预设模式</div>
      <div class="flex flex-wrap gap-1">
        {#each EQ_PRESETS.slice(0, 4) as preset (preset.id)}
          <button
            type="button"
            onclick={() => studio.setEqPreset(preset.id)}
            class={`rounded-lg border px-2 py-1 text-[11px] font-medium transition-colors ${
              studio.snapshot.eqPreset === preset.id
                ? 'border-accent-cyan/70 bg-accent-cyan/15 text-accent-cyan'
                : 'border-studio-border bg-studio-bg/70 text-studio-muted hover:text-studio-ink'
            }`}
          >
            {preset.label}
          </button>
        {/each}
      </div>
    </section>

    <!-- Footer Button: Open Main Studio Console -->
    <footer class="border-t border-studio-border-soft pt-2.5">
      <button
        type="button"
        onclick={() => studio.openMainWindow()}
        class="flex w-full items-center justify-center gap-2 rounded-xl bg-accent-amber px-3 py-2 text-xs font-semibold text-studio-bg transition-opacity hover:opacity-90"
      >
        <ExternalLink class="h-3.5 w-3.5" />
        <span>展开主控台</span>
      </button>
    </footer>
  </div>
</div>
