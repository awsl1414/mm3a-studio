<script lang="ts">
import { Activity, Cpu, RefreshCw, Terminal, Trash2 } from '@lucide/svelte';
import { I2C_REGISTERS } from '../lib/defaults';
import { studio } from '../lib/studio.svelte';

let filterBus = $state<'all' | '0x58' | '0x5C'>('all');

let visibleRegisters = $derived(
  filterBus === 'all'
    ? I2C_REGISTERS
    : I2C_REGISTERS.filter((item) => item.busAddress === filterBus),
);

function levelBadgeClass(level: string): string {
  if (level === 'WARN') return 'bg-accent-amber/15 text-accent-amber border-accent-amber/40';
  if (level === 'I2C') return 'bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40';
  if (level === 'USB') return 'bg-accent-emerald/15 text-accent-emerald border-accent-emerald/40';
  return 'bg-studio-elevated text-studio-muted border-studio-border';
}
</script>

<div class="space-y-4">
  <!-- Dual ACM8625S I2C Inspector + RAM/EP0 Trace -->
  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 lg:col-span-8">
      <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Cpu class="h-4 w-4 text-accent-cyan" />
          <h2 class="text-sm font-semibold text-studio-ink">双 ACM8625S 功放 I2C 寄存器检视</h2>
        </div>

        <div class="inline-flex rounded-lg border border-studio-border bg-studio-bg p-0.5 font-mono text-[11px]">
          {#each ['all', '0x58', '0x5C'] as bus (bus)}
            <button
              type="button"
              onclick={() => (filterBus = bus as 'all' | '0x58' | '0x5C')}
              class={`rounded-md px-2 py-1 ${
                filterBus === bus
                  ? 'bg-accent-cyan/20 text-accent-cyan'
                  : 'text-studio-muted hover:text-studio-ink'
              }`}
            >
              {bus === 'all' ? '全部总线' : bus}
            </button>
          {/each}
        </div>
      </div>

      <div class="overflow-x-auto rounded-xl border border-studio-border-soft">
        <table class="w-full text-left font-mono text-xs">
          <thead class="bg-studio-bg text-[11px] text-studio-subtle">
            <tr>
              <th class="px-3 py-2">I2C 地址</th>
              <th class="px-3 py-2">寄存器</th>
              <th class="px-3 py-2">字段</th>
              <th class="px-3 py-2">当前值</th>
              <th class="px-3 py-2">解码说明</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-studio-border-soft bg-studio-surface">
            {#each visibleRegisters as reg (`${reg.busAddress}-${reg.regHex}`)}
              <tr class="hover:bg-studio-elevated/40">
                <td class="px-3 py-2 text-accent-cyan">{reg.busAddress}</td>
                <td class="px-3 py-2 text-accent-amber">{reg.regHex}</td>
                <td class="px-3 py-2 text-studio-ink">{reg.name}</td>
                <td class="px-3 py-2 font-semibold text-studio-ink">{reg.valueHex}</td>
                <td class="px-3 py-2 font-sans text-studio-muted">{reg.decoded}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>

    <!-- RAM / EP0 Trace Card -->
    <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 lg:col-span-4 space-y-3">
      <div class="flex items-center justify-between">
        <div class="flex items-center gap-2">
          <Activity class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">RAM / EP0 追踪面板</h3>
        </div>
        <span class="rounded border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[10px] text-studio-muted">
          {studio.isCustomV2Full ? 'LIVE' : 'READONLY'}
        </span>
      </div>

      <div class="space-y-2 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3 font-mono text-xs">
        <div class="flex justify-between">
          <span class="text-studio-subtle">USB VID:PID</span>
          <span class="text-studio-ink">{studio.snapshot.stream.usbVidPid}</span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">EP0 Control MTU</span>
          <span class="text-accent-cyan">64 Bytes</span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">Ring Buffer Used</span>
          <span class="text-accent-emerald tabular-nums">1.4 KB / 4.0 KB</span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">NVRAM Base Addr</span>
          <span class="text-studio-ink">0x001F_8000</span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">Flash Lock State</span>
          <span class={studio.snapshot.firmware.flashProtectionEnabled ? 'text-accent-amber' : 'text-accent-emerald'}>
            {studio.snapshot.firmware.flashProtectionEnabled ? 'PROTECTED' : 'UNLOCKED (v2)'}
          </span>
        </div>
      </div>

      <button
        type="button"
        onclick={() => studio.setMasterVolume(studio.snapshot.masterVolume)}
        class="flex w-full items-center justify-center gap-2 rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
      >
        <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" />
        <span>触发一次 EP0 / I2C 状态回读</span>
      </button>
    </section>
  </div>

  <!-- Live Ring-Buffer Log Viewer -->
  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Terminal class="h-4 w-4 text-accent-emerald" />
        <h3 class="text-sm font-semibold text-studio-ink">免拆环形缓冲区实时日志 (Ring-Buffer)</h3>
      </div>

      <button
        type="button"
        onclick={() => studio.clearLogs()}
        class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-xs text-studio-muted hover:text-studio-ink"
      >
        <Trash2 class="h-3.5 w-3.5" />
        <span>清空</span>
      </button>
    </div>

    <div class="max-h-64 space-y-1.5 overflow-y-auto rounded-xl border border-studio-border-soft bg-studio-bg p-3 font-mono text-xs">
      {#if studio.logs.length === 0}
        <p class="py-6 text-center text-studio-subtle">暂无调试帧，操作主控台任意滑块即可产生实时回执日志</p>
      {:else}
        {#each studio.logs as entry (entry.id)}
          <div class="flex flex-wrap items-baseline gap-2 leading-relaxed">
            <span class="text-studio-subtle tabular-nums">{entry.timestamp}</span>
            <span class={`rounded border px-1.5 py-0.2 text-[10px] ${levelBadgeClass(entry.level)}`}>
              {entry.level}
            </span>
            <span class="text-accent-cyan">[{entry.source}]</span>
            <span class="text-studio-ink">{entry.message}</span>
          </div>
        {/each}
      {/if}
    </div>
  </section>
</div>
