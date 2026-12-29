<script lang="ts">
import {
  BadgeCheck,
  Download,
  FileUp,
  Globe,
  Heart,
  RotateCcw,
  Sliders,
  Sparkles,
  UserCheck,
} from '@lucide/svelte';
import { COMMUNITY_PRESETS, EQ_PRESETS } from '../lib/defaults';
import { studio } from '../lib/studio.svelte';
import PeqCurve from './PeqCurve.svelte';

let selectedBandIndex = $state(1);
let apoImportStatus = $state<string | null>(null);

let selectedBand = $derived(
  studio.snapshot.peqBands[selectedBandIndex] ?? studio.snapshot.peqBands[0],
);

function updateBandGain(event: Event): void {
  const value = Number((event.currentTarget as HTMLInputElement).value);
  void studio.updatePeqBand({ ...selectedBand, gainDb: value });
}

function updateBandQ(event: Event): void {
  const value = Number((event.currentTarget as HTMLInputElement).value);
  void studio.updatePeqBand({ ...selectedBand, q: value });
}

function toggleBandEnabled(): void {
  void studio.updatePeqBand({ ...selectedBand, enabled: !selectedBand.enabled });
}

function simulateApoImport(): void {
  apoImportStatus = '已解析 REW / Equalizer APO 参数（8 段双二阶滤波系数已就绪）';
  void studio.setEqPreset('desk_boundary');
}
</script>

<div class="space-y-4">
  <!-- Interactive 8-Band PEQ Editor -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div>
        <div class="flex items-center gap-2">
          <Sliders class="h-4 w-4 text-accent-cyan" />
          <h2 class="text-sm font-semibold text-studio-ink">8 段参数均衡器 · 实时频响预览</h2>
        </div>
        <p class="text-xs text-studio-muted">点击曲线上的节点或下方频段卡片微调增益与 Q 值</p>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onclick={simulateApoImport}
          class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          <FileUp class="h-3.5 w-3.5 text-accent-amber" />
          <span>导入 Room Cal / APO 文本</span>
        </button>
        <button
          type="button"
          onclick={() => studio.setEqPreset('monitor_flat')}
          class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          <RotateCcw class="h-3.5 w-3.5" />
          <span>平直归零</span>
        </button>
      </div>
    </div>

    {#if apoImportStatus}
      <div class="mb-3 rounded-xl border border-accent-emerald/35 bg-accent-emerald/10 px-3 py-2 text-xs text-accent-emerald">
        {apoImportStatus}
      </div>
    {/if}

    <PeqCurve
      bands={studio.snapshot.peqBands}
      selectedIndex={selectedBandIndex}
      onSelect={(idx) => (selectedBandIndex = idx)}
    />

    <!-- Band Selector Strip -->
    <div class="mt-3 grid grid-cols-4 gap-2 sm:grid-cols-8">
      {#each studio.snapshot.peqBands as band (band.index)}
        <button
          type="button"
          onclick={() => (selectedBandIndex = band.index)}
          class={`rounded-xl border px-2 py-2 text-center transition-colors ${
            band.index === selectedBandIndex
              ? 'border-accent-amber bg-accent-amber/12 text-studio-ink'
              : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
          }`}
        >
          <div class="font-mono text-[10px] text-studio-subtle">
            {band.freqHz >= 1000 ? `${band.freqHz / 1000}kHz` : `${band.freqHz}Hz`}
          </div>
          <div class="mt-0.5 font-mono text-xs font-semibold tabular-nums">
            {band.gainDb > 0 ? `+${band.gainDb.toFixed(1)}` : band.gainDb.toFixed(1)}
          </div>
        </button>
      {/each}
    </div>

    <!-- Active Band Detail Controls -->
    {#if selectedBand}
      <div class="mt-3 grid grid-cols-1 gap-3 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3.5 md:grid-cols-3">
        <div>
          <div class="mb-1.5 flex items-center justify-between text-xs">
            <span class="text-studio-muted">Band #{selectedBand.index + 1} 增益</span>
            <span class="font-mono text-accent-amber tabular-nums">
              {selectedBand.gainDb > 0 ? '+' : ''}{selectedBand.gainDb.toFixed(1)} dB
            </span>
          </div>
          <input
            type="range"
            min="-12"
            max="12"
            step="0.2"
            value={selectedBand.gainDb}
            oninput={updateBandGain}
            aria-label="当前频段增益"
            class="studio-fader w-full"
          />
        </div>

        <div>
          <div class="mb-1.5 flex items-center justify-between text-xs">
            <span class="text-studio-muted">品质因数 (Q 值)</span>
            <span class="font-mono text-accent-cyan tabular-nums">{selectedBand.q.toFixed(1)}</span>
          </div>
          <input
            type="range"
            min="0.5"
            max="6.0"
            step="0.1"
            value={selectedBand.q}
            oninput={updateBandQ}
            aria-label="当前频段 Q 值"
            class="studio-fader w-full"
          />
        </div>

        <div class="flex items-center justify-between gap-2 md:justify-end">
          <span class="font-mono text-xs text-studio-muted">中心频率 {selectedBand.freqHz} Hz</span>
          <button
            type="button"
            onclick={toggleBandEnabled}
            class={`rounded-lg border px-3 py-1.5 text-xs font-medium ${
              selectedBand.enabled
                ? 'border-accent-emerald/50 bg-accent-emerald/15 text-accent-emerald'
                : 'border-studio-border bg-studio-surface text-studio-muted'
            }`}
          >
            {selectedBand.enabled ? '频段已启用' : '已旁通'}
          </button>
        </div>
      </div>
    {/if}

    <!-- Built-in Preset Pills -->
    <div class="mt-3 flex flex-wrap items-center gap-2">
      <span class="text-xs text-studio-muted">内置参考预设：</span>
      {#each EQ_PRESETS as preset (preset.id)}
        <button
          type="button"
          onclick={() => studio.setEqPreset(preset.id)}
          class={`rounded-lg border px-2.5 py-1 text-xs transition-colors ${
            studio.snapshot.eqPreset === preset.id
              ? 'border-accent-cyan/70 bg-accent-cyan/15 text-accent-cyan'
              : 'border-studio-border bg-studio-surface text-studio-muted hover:text-studio-ink'
          }`}
        >
          {preset.label}
        </button>
      {/each}
    </div>
  </section>

  <!-- MOONDROP Hub Community Client -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
      <div>
        <div class="flex items-center gap-2">
          <Globe class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">水月雨官方调音社区 · MOONDROP Hub</h3>
        </div>
        <p class="font-mono text-[11px] text-studio-muted">
          hub.moondroplab.tech · 一键试听并同步云端 PEQ 曲线至 MM3A DSP
        </p>
      </div>

      <button
        type="button"
        onclick={() => studio.toggleHubAuth()}
        class={`inline-flex items-center gap-2 rounded-xl border px-3 py-1.5 text-xs font-medium transition-colors ${
          studio.hubSignedIn
            ? 'border-accent-emerald/50 bg-accent-emerald/10 text-accent-emerald'
            : 'border-accent-amber/50 bg-accent-amber/10 text-accent-amber hover:bg-accent-amber/20'
        }`}
      >
        <UserCheck class="h-3.5 w-3.5" />
        <span>{studio.hubSignedIn ? `已同步：${studio.hubAccountName}` : '登录并同步水月雨账号'}</span>
      </button>
    </div>

    <div class="grid grid-cols-1 gap-3 md:grid-cols-3">
      {#each COMMUNITY_PRESETS as item (item.id)}
        <article class="flex flex-col justify-between rounded-xl border border-studio-border bg-studio-surface p-3.5">
          <div>
            <div class="mb-2 flex items-center justify-between gap-2">
              <span class="inline-flex items-center gap-1 rounded-md border border-accent-cyan/30 bg-accent-cyan/10 px-2 py-0.5 text-[10px] font-medium text-accent-cyan">
                <Sparkles class="h-3 w-3" />
                {item.tag}
              </span>
              {#if item.verified}
                <BadgeCheck class="h-4 w-4 text-accent-amber" />
              {/if}
            </div>
            <h4 class="text-sm font-semibold text-studio-ink">{item.title}</h4>
            <p class="mt-1 text-xs leading-relaxed text-studio-muted">{item.summary}</p>
          </div>

          <div class="mt-4 flex items-center justify-between border-t border-studio-border-soft pt-3">
            <div class="flex items-center gap-3 font-mono text-[11px] text-studio-subtle tabular-nums">
              <span>{item.author}</span>
              <span class="inline-flex items-center gap-1">
                <Heart class="h-3 w-3" />
                {item.likes}
              </span>
            </div>
            <button
              type="button"
              onclick={() => studio.applyCommunityPreset(item)}
              class="inline-flex items-center gap-1 rounded-lg bg-accent-amber/15 px-2.5 py-1 text-xs font-medium text-accent-amber hover:bg-accent-amber/25"
            >
              <Download class="h-3 w-3" />
              应用
            </button>
          </div>
        </article>
      {/each}
    </div>
  </section>
</div>
