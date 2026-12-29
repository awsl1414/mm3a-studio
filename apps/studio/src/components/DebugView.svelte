<script lang="ts">
import {
  Activity,
  Cpu,
  Database,
  RefreshCw,
  ShieldAlert,
  Terminal,
  Trash2,
  Wrench,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { I2C_LIMITS } from '../lib/constants';
import { deviceStore, i18nStore, logsStore } from '../lib/stores';
import type { I2cRegisterSnapshot } from '../lib/types';

let filterBus = $state<'all' | '0x58' | '0x5C'>('all');
let previewRegisters = $state<readonly I2cRegisterSnapshot[]>([]);

// 受控双 ACM8625S I2C 表单状态
let selectedBus = $state<'0x58' | '0x5C'>('0x58');
let i2cPageHex = $state('0x04');
let i2cRegHex = $state('0x07');
let i2cValHex = $state('0x48');

let m = $derived(i18nStore.m);

onMount(() => {
  if (import.meta.env.DEV && deviceStore.isPreviewMode) {
    void import('../lib/defaults').then(({ DEV_MOCK_I2C_REGISTERS }) => {
      previewRegisters = DEV_MOCK_I2C_REGISTERS;
    });
  }
});

let effectiveRegisters = $derived(
  deviceStore.debugRegisters.length > 0 ? deviceStore.debugRegisters : previewRegisters,
);

let visibleRegisters = $derived(
  filterBus === 'all'
    ? effectiveRegisters
    : effectiveRegisters.filter((item) => item.busAddress === filterBus),
);

function parseHexByte(raw: string): number {
  const cleaned = raw.trim().replace(/^0x/i, '');
  const parsed = Number.parseInt(cleaned, 16);
  if (!Number.isFinite(parsed)) return -1;
  return parsed;
}

async function handleReadI2c(): Promise<void> {
  const page = parseHexByte(i2cPageHex);
  const reg = parseHexByte(i2cRegHex);
  const entry = await deviceStore.readAcmI2cRegister(selectedBus, page, reg);
  if (entry) {
    i2cValHex = entry.valueHex;
  }
}

async function handleWriteI2c(): Promise<void> {
  const page = parseHexByte(i2cPageHex);
  const reg = parseHexByte(i2cRegHex);
  const value = parseHexByte(i2cValHex);
  await deviceStore.writeAcmI2cRegister(selectedBus, page, reg, value);
}

async function handleCaptureRam(): Promise<void> {
  await deviceStore.readDebugRamSnapshot();
}

function levelBadgeClass(level: string): string {
  if (level === 'WARN') return 'bg-accent-amber/15 text-accent-amber border-accent-amber/40';
  if (level === 'I2C') return 'bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40';
  if (level === 'USB') return 'bg-accent-emerald/15 text-accent-emerald border-accent-emerald/40';
  return 'bg-studio-elevated text-studio-muted border-studio-border';
}
</script>

<div class="space-y-4">
  <!-- 双 ACM8625S 分频安全红线横幅（始终可见） -->
  <div
    role="alert"
    class="flex items-start gap-3 rounded-2xl border border-accent-rose/55 bg-accent-rose/10 p-4 text-xs"
  >
    <ShieldAlert class="mt-0.5 h-5 w-5 shrink-0 text-accent-rose" />
    <div class="space-y-1">
      <p class="font-bold text-accent-rose">{m.debug.ampBus.crossoverWarningTitle}</p>
      <p class="leading-relaxed text-studio-ink">{m.debug.ampBus.crossoverWarningBody}</p>
    </div>
  </div>

  {#if !deviceStore.isDebugTrack}
    <section class="rounded-2xl border border-accent-amber/50 bg-accent-amber/10 p-4 text-xs">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="space-y-1">
          <div class="flex items-center gap-2">
            <Wrench class="h-4 w-4 text-accent-amber" />
            <h3 class="text-sm font-semibold text-studio-ink">{m.debug.ampBus.requiresDebugTitle}</h3>
            <span class="rounded border border-accent-amber/45 bg-accent-amber/15 px-1.5 py-0.5 font-mono text-[10px] text-accent-amber">
              {m.common.requiresTrack.v2Debug}
            </span>
          </div>
          <p class="leading-relaxed text-studio-muted">{m.debug.ampBus.requiresDebugBody}</p>
        </div>

        <button
          type="button"
          onclick={() => (deviceStore.activeSection = 'firmware')}
          class="shrink-0 rounded-xl bg-accent-amber px-3.5 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-90"
        >
          {m.debug.ampBus.goToFirmwareButton}
        </button>
      </div>
    </section>
  {/if}

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 lg:col-span-8 space-y-4">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Cpu class="h-4 w-4 text-accent-cyan" />
          <div>
            <h2 class="text-sm font-semibold text-studio-ink">{m.debug.ampBus.title}</h2>
            <p class="text-[11px] text-studio-muted">
              {m.debug.ampBus.mappingSubtitle(
                deviceStore.snapshot.diagnostics.ampRightMasterAddr,
                deviceStore.snapshot.diagnostics.ampLeftSlaveAddr,
              )}
            </p>
          </div>
        </div>

        {#if effectiveRegisters.length > 0}
          <div class="inline-flex rounded-lg border border-studio-border bg-studio-bg p-0.5 font-mono text-[11px]">
            {#each ['all', ...I2C_LIMITS.BUS_ADDRESSES] as bus (bus)}
              <button
                type="button"
                onclick={() => (filterBus = bus as 'all' | '0x58' | '0x5C')}
                class={`rounded-md px-2 py-1 ${
                  filterBus === bus
                    ? 'bg-accent-cyan/20 text-accent-cyan'
                    : 'text-studio-muted hover:text-studio-ink'
                }`}
              >
                {bus === 'all' ? m.debug.ampBus.filterAll : bus}
              </button>
            {/each}
          </div>
        {/if}
      </div>

      <!-- 受控双 ACM8625S I2C 读写表单（仅 v2-debug 启用） -->
      <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3.5">
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs font-semibold text-studio-ink">{m.debug.ampBus.i2cFormTitle}</span>
          {#if !deviceStore.isDebugTrack}
            <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
              {m.common.requiresTrack.v2Debug}
            </span>
          {/if}
        </div>

        <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-4">
          <div>
            <label for="i2c-bus-select" class="mb-1 block text-[11px] text-studio-muted">
              {m.debug.ampBus.busLabel}
            </label>
            <select
              id="i2c-bus-select"
              disabled={!deviceStore.isDebugTrack}
              bind:value={selectedBus}
              class="w-full rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink disabled:opacity-45"
            >
              <option value="0x58">{m.debug.ampBus.busRightMaster}</option>
              <option value="0x5C">{m.debug.ampBus.busLeftSlave}</option>
            </select>
          </div>

          <div>
            <label for="i2c-page-input" class="mb-1 block text-[11px] text-studio-muted">
              {m.debug.ampBus.pageLabel}
            </label>
            <input
              id="i2c-page-input"
              type="text"
              disabled={!deviceStore.isDebugTrack}
              bind:value={i2cPageHex}
              class="w-full rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink disabled:opacity-45"
            />
          </div>

          <div>
            <label for="i2c-reg-input" class="mb-1 block text-[11px] text-studio-muted">
              {m.debug.ampBus.regLabel}
            </label>
            <input
              id="i2c-reg-input"
              type="text"
              disabled={!deviceStore.isDebugTrack}
              bind:value={i2cRegHex}
              class="w-full rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink disabled:opacity-45"
            />
          </div>

          <div>
            <label for="i2c-val-input" class="mb-1 block text-[11px] text-studio-muted">
              {m.debug.ampBus.valueLabel}
            </label>
            <input
              id="i2c-val-input"
              type="text"
              disabled={!deviceStore.isDebugTrack}
              bind:value={i2cValHex}
              class="w-full rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink disabled:opacity-45"
            />
          </div>
        </div>

        <div class="flex flex-wrap items-center justify-end gap-2">
          <button
            type="button"
            disabled={!deviceStore.isDebugTrack}
            onclick={() => void handleReadI2c()}
            class="rounded-xl border border-accent-cyan/50 bg-accent-cyan/12 px-3 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20 disabled:cursor-not-allowed disabled:opacity-45"
          >
            {m.debug.ampBus.readButton}
          </button>
          <button
            type="button"
            disabled={!deviceStore.isDebugTrack}
            onclick={() => void handleWriteI2c()}
            class="rounded-xl border border-accent-amber/55 bg-accent-amber/15 px-3 py-1.5 text-xs font-semibold text-accent-amber hover:bg-accent-amber/25 disabled:cursor-not-allowed disabled:opacity-45"
          >
            {m.debug.ampBus.writeButton}
          </button>
        </div>
      </div>

      {#if visibleRegisters.length > 0}
        <div class="overflow-x-auto rounded-xl border border-studio-border-soft">
          <table class="w-full text-left font-mono text-xs">
            <thead class="bg-studio-bg text-[11px] text-studio-subtle">
              <tr>
                <th class="px-3 py-2">{m.debug.ampBus.columns.i2cAddress}</th>
                <th class="px-3 py-2">{m.debug.ampBus.columns.channelRole}</th>
                <th class="px-3 py-2">{m.debug.ampBus.columns.register}</th>
                <th class="px-3 py-2">{m.debug.ampBus.columns.field}</th>
                <th class="px-3 py-2">{m.debug.ampBus.columns.value}</th>
                <th class="px-3 py-2">{m.debug.ampBus.columns.description}</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-studio-border-soft bg-studio-surface">
              {#each visibleRegisters as reg (`${reg.busAddress}-${reg.regHex}`)}
                <tr class="hover:bg-studio-elevated/40">
                  <td class="px-3 py-2 text-accent-cyan">{reg.busAddress}</td>
                  <td class="px-3 py-2 font-sans text-studio-muted">{reg.channelLabel}</td>
                  <td class="px-3 py-2 text-accent-amber">{reg.regHex}</td>
                  <td class="px-3 py-2 text-studio-ink">{reg.name}</td>
                  <td class="px-3 py-2 font-semibold text-studio-ink">{reg.valueHex}</td>
                  <td class="px-3 py-2 font-sans text-studio-muted">{reg.decoded}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <div class="rounded-xl border border-studio-border-soft bg-studio-bg/75 p-4 text-xs leading-relaxed text-studio-muted">
          <p class="font-medium text-studio-ink">{m.debug.ampBus.lockedTopologyTitle}</p>
          <p class="mt-1">{m.debug.ampBus.lockedTopologyBody}</p>
        </div>
      {/if}
    </section>

    <section class="rounded-2xl border border-studio-border bg-studio-panel p-4 lg:col-span-4 space-y-3">
      <div class="flex items-center justify-between">
        <div class="flex items-center gap-2">
          <Activity class="h-4 w-4 text-accent-amber" />
          <h3 class="text-sm font-semibold text-studio-ink">{m.debug.hidSummary.title}</h3>
        </div>
        <span class="rounded border border-studio-border bg-studio-bg px-2 py-0.5 font-mono text-[10px] text-studio-muted">
          rev #{deviceStore.snapshot.revision}
        </span>
      </div>

      <div class="space-y-2 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-3 font-mono text-xs">
        <div class="flex justify-between">
          <span class="text-studio-subtle">{m.debug.hidSummary.usbVidPid}</span>
          <span class="text-studio-ink">{deviceStore.snapshot.diagnostics.usbVidPid}</span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">{m.debug.hidSummary.hidReportIdLen}</span>
          <span class="text-accent-cyan">
            {deviceStore.snapshot.diagnostics.hidReportId} · {deviceStore.snapshot.diagnostics.hidReportLen} Bytes
          </span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">{m.debug.hidSummary.rightMasterAmp}</span>
          <span class="text-studio-ink">ACM8625S @ {deviceStore.snapshot.diagnostics.ampRightMasterAddr}</span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">{m.debug.hidSummary.leftSlaveAmp}</span>
          <span class="text-studio-ink">ACM8625S @ {deviceStore.snapshot.diagnostics.ampLeftSlaveAddr}</span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">{m.debug.hidSummary.nvramOffset}</span>
          <span class="text-studio-ink">Page 0 {deviceStore.snapshot.diagnostics.nvramPage0V2Offset}</span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">{m.debug.hidSummary.fotContainerPid}</span>
          <span class="text-studio-ink">
            {i18nStore.formatNumber(deviceStore.snapshot.diagnostics.fotExpectedSize)} B · {deviceStore.snapshot.diagnostics.romProductId}
          </span>
        </div>
        <div class="flex justify-between">
          <span class="text-studio-subtle">{m.debug.hidSummary.flashGuardLabel}</span>
          <span class={deviceStore.flashWearOnPreGain ? 'text-accent-amber' : 'text-accent-emerald'}>
            {deviceStore.flashWearOnPreGain
              ? m.debug.hidSummary.flashGuardLocked
              : m.debug.hidSummary.flashGuardZeroWear}
          </span>
        </div>
      </div>

      <button
        type="button"
        onclick={() => void deviceStore.refreshSnapshot()}
        class="flex w-full items-center justify-center gap-2 rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
      >
        <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" />
        <span>{m.debug.hidSummary.readbackButton}</span>
      </button>

      <!-- 只读 RAM / NVRAM 诊断快照 -->
      <div class="space-y-2.5 border-t border-studio-border-soft pt-3">
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-1.5">
            <Database class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-semibold text-studio-ink">{m.debug.ampBus.ramSnapshotTitle}</span>
          </div>
          <button
            type="button"
            disabled={!deviceStore.isDebugTrack}
            onclick={() => void handleCaptureRam()}
            class="rounded-lg border border-accent-cyan/45 bg-accent-cyan/10 px-2.5 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/20 disabled:cursor-not-allowed disabled:opacity-45"
          >
            {m.debug.ampBus.captureRamButton}
          </button>
        </div>

        {#if deviceStore.debugRamSnapshot}
          <div class="space-y-1.5 rounded-xl border border-studio-border-soft bg-studio-bg/75 p-2.5 font-mono text-[11px]">
            <div class="flex justify-between gap-2">
              <span class="text-studio-subtle">{m.debug.ampBus.ramFields.capturedAt}</span>
              <span class="truncate text-studio-ink">{deviceStore.debugRamSnapshot.capturedAt}</span>
            </div>
            <div class="flex justify-between gap-2">
              <span class="text-studio-subtle">{m.debug.ampBus.ramFields.crc8}</span>
              <span class="text-accent-emerald">{deviceStore.debugRamSnapshot.v2CfgCrc8Hex}</span>
            </div>
            <div class="flex justify-between gap-2">
              <span class="text-studio-subtle">{m.debug.ampBus.ramFields.flags}</span>
              <span class="text-accent-amber">{deviceStore.debugRamSnapshot.v2FlagsHex}</span>
            </div>
            <div>
              <span class="text-studio-subtle">{m.debug.ampBus.ramFields.nvramHex}</span>
              <p class="mt-0.5 break-all rounded bg-studio-surface p-1.5 text-[10px] text-studio-ink">
                {deviceStore.debugRamSnapshot.nvramPage0Hex}
              </p>
            </div>
            <div class="flex justify-between gap-2">
              <span class="text-studio-subtle">{m.debug.ampBus.ramFields.btTelemetry}</span>
              <span class="text-accent-cyan">
                codec={deviceStore.debugRamSnapshot.btCodecCode ?? '-'} · {deviceStore.debugRamSnapshot.btLatencyMs ?? '-'}ms · links={deviceStore.debugRamSnapshot.btLinkCount ?? 0}
              </span>
            </div>
          </div>
        {:else}
          <p class="rounded-xl border border-studio-border-soft bg-studio-bg/75 p-2.5 text-[11px] text-studio-muted">
            {m.debug.ampBus.ramEmptyHint}
          </p>
        {/if}
      </div>
    </section>
  </div>

  <section class="rounded-2xl border border-studio-border bg-studio-panel p-4">
    <div class="mb-3 flex items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Terminal class="h-4 w-4 text-accent-emerald" />
        <h3 class="text-sm font-semibold text-studio-ink">{m.debug.logs.title}</h3>
      </div>

      <button
        type="button"
        onclick={() => logsStore.clear()}
        class="inline-flex items-center gap-1.5 rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-xs text-studio-muted hover:text-studio-ink"
      >
        <Trash2 class="h-3.5 w-3.5" />
        <span>{m.debug.logs.clearButton}</span>
      </button>
    </div>

    <div class="max-h-64 space-y-1.5 overflow-y-auto rounded-xl border border-studio-border-soft bg-studio-bg p-3 font-mono text-xs">
      {#if logsStore.entries.length === 0}
        <p class="py-6 text-center text-studio-subtle">{m.debug.logs.emptyPrompt}</p>
      {:else}
        {#each logsStore.entries as entry (entry.id)}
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
