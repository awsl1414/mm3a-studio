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
import { decodeBtCodecLabel, I2C_LIMITS } from '../lib/constants';
import { debugStore, deviceStore, logsStore } from '../lib/stores';
import type { I2cRegisterSnapshot } from '../lib/types';
import { parseStrictHexByte } from '../lib/validation';
import { useViewActive, useViewI18n } from '../lib/view-active-context';
import PersistencePolicyControl from './PersistencePolicyControl.svelte';
import {
  InfoTip,
  KeyValueRow,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  StatusBanner,
} from './ui';

type DebugBusFilter = 'all' | '0x58' | '0x5C';
type DebugTargetBus = '0x58' | '0x5C';
type DebugLogLevelFilter = 'ALL' | 'INFO' | 'WARN' | 'I2C' | 'USB';

const BUS_FILTER_ITEMS: ReadonlyArray<{ id: DebugBusFilter }> = [
  { id: 'all' },
  ...I2C_LIMITS.BUS_ADDRESSES.map((bus) => ({ id: bus as DebugBusFilter })),
];
const TARGET_BUS_ITEMS: ReadonlyArray<{ id: DebugTargetBus }> = [{ id: '0x58' }, { id: '0x5C' }];
const LOG_LEVEL_ITEMS: ReadonlyArray<{ id: DebugLogLevelFilter }> = [
  { id: 'ALL' },
  { id: 'INFO' },
  { id: 'WARN' },
  { id: 'I2C' },
  { id: 'USB' },
];

let filterBus = $state<'all' | '0x58' | '0x5C'>('all');
let logLevelFilter = $state<'ALL' | 'INFO' | 'WARN' | 'I2C' | 'USB'>('ALL');
let previewRegisters = $state<readonly I2cRegisterSnapshot[]>([]);

// 受控双 ACM8625S I2C 表单状态
let selectedBus = $state<'0x58' | '0x5C'>('0x58');
let i2cPageHex = $state('0x04');
let i2cRegHex = $state('0x07');
let i2cValHex = $state('0x48');
let i2cValidationError = $state<string | null>(null);

const isViewActive = useViewActive();
const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

onMount(() => {
  if ((import.meta.env.DEV || __MM3A_DEV_BUNDLE__) && deviceStore.isPreviewMode) {
    void import('../lib/defaults').then(({ DEV_MOCK_I2C_REGISTERS }) => {
      previewRegisters = DEV_MOCK_I2C_REGISTERS;
    });
  }
});

let cachedRevision = deviceStore.snapshot.revision;
let displayedRevision = $derived.by(() => {
  if (!isViewActive()) return cachedRevision;
  cachedRevision = deviceStore.snapshot.revision;
  return cachedRevision;
});

let cachedDiagnostics = deviceStore.snapshot.diagnostics;
let displayedDiagnostics = $derived.by(() => {
  if (!isViewActive()) return cachedDiagnostics;
  cachedDiagnostics = deviceStore.snapshot.diagnostics;
  return cachedDiagnostics;
});

let cachedFlashWear = deviceStore.flashWearOnPreGain;
let displayedFlashWear = $derived.by(() => {
  if (!isViewActive()) return cachedFlashWear;
  cachedFlashWear = deviceStore.flashWearOnPreGain;
  return cachedFlashWear;
});

let cachedIsDebugTrack = deviceStore.isDebugTrack;
let displayedIsDebugTrack = $derived.by(() => {
  if (!isViewActive()) return cachedIsDebugTrack;
  cachedIsDebugTrack = deviceStore.isDebugTrack;
  return cachedIsDebugTrack;
});

let cachedRamSnapshot = debugStore.ramSnapshot;
let displayedRamSnapshot = $derived.by(() => {
  if (!isViewActive()) return cachedRamSnapshot;
  cachedRamSnapshot = debugStore.ramSnapshot;
  return cachedRamSnapshot;
});

let cachedEffectiveRegisters: readonly I2cRegisterSnapshot[] = [];
let effectiveRegisters = $derived.by(() => {
  if (!isViewActive()) return cachedEffectiveRegisters;
  cachedEffectiveRegisters =
    debugStore.registers.length > 0 ? debugStore.registers : previewRegisters;
  return cachedEffectiveRegisters;
});

let visibleRegisters = $derived(
  filterBus === 'all'
    ? effectiveRegisters
    : effectiveRegisters.filter((item) => item.busAddress === filterBus),
);

let cachedFilteredLogs: typeof logsStore.entries = [];
let filteredLogEntries = $derived.by(() => {
  if (!isViewActive()) return cachedFilteredLogs;
  cachedFilteredLogs =
    logLevelFilter === 'ALL'
      ? logsStore.entries
      : logsStore.entries.filter((entry) => entry.level === logLevelFilter);
  return cachedFilteredLogs;
});

async function handleReadI2c(): Promise<void> {
  const page = parseStrictHexByte(i2cPageHex);
  if (page === null) {
    i2cValidationError = m.debug.ampBus.invalidHexError(m.debug.ampBus.pageLabel);
    return;
  }
  const reg = parseStrictHexByte(i2cRegHex);
  if (reg === null) {
    i2cValidationError = m.debug.ampBus.invalidHexError(m.debug.ampBus.regLabel);
    return;
  }
  i2cValidationError = null;
  const entry = await debugStore.readAcmI2cRegister(selectedBus, page, reg);
  if (entry) {
    i2cValHex = entry.valueHex;
  }
}

async function handleWriteI2c(): Promise<void> {
  const page = parseStrictHexByte(i2cPageHex);
  if (page === null) {
    i2cValidationError = m.debug.ampBus.invalidHexError(m.debug.ampBus.pageLabel);
    return;
  }
  const reg = parseStrictHexByte(i2cRegHex);
  if (reg === null) {
    i2cValidationError = m.debug.ampBus.invalidHexError(m.debug.ampBus.regLabel);
    return;
  }
  const value = parseStrictHexByte(i2cValHex);
  if (value === null) {
    i2cValidationError = m.debug.ampBus.invalidHexError(m.debug.ampBus.valueLabel);
    return;
  }
  i2cValidationError = null;
  await debugStore.writeAcmI2cRegister(selectedBus, page, reg, value);
}

async function handleCaptureRam(): Promise<void> {
  await debugStore.readRamSnapshot();
}

function levelBadgeClass(level: string): string {
  if (level === 'WARN') return 'bg-accent-amber/15 text-accent-amber border-accent-amber/40';
  if (level === 'I2C') return 'bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40';
  if (level === 'USB') return 'bg-accent-emerald/15 text-accent-emerald border-accent-emerald/40';
  return 'bg-studio-elevated text-studio-muted border-studio-border';
}

function ringCategoryBadgeClass(category: string): string {
  if (category === 'ep0')
    return 'bg-accent-emerald/15 text-accent-emerald border-accent-emerald/40';
  if (category === 'i2c') return 'bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40';
  if (category === 'agent') return 'bg-accent-amber/15 text-accent-amber border-accent-amber/40';
  return 'bg-studio-elevated text-studio-muted border-studio-border';
}

function ringEventLabel(name: string): string {
  const dict = m.debug.ampBus.ringEventNames as Record<string, string>;
  return dict[name] ?? name;
}
</script>

<PageContainer>
  {#if !displayedIsDebugTrack}
    <StatusBanner variant="warning" compact title={m.debug.ampBus.requiresDebugTitle}>
      {#snippet icon()}
        <Wrench class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}
      <p>{m.debug.ampBus.requiresDebugBody}</p>
      {#snippet action()}
        <button
          type="button"
          onclick={() => (deviceStore.activeSection = 'firmware')}
          class="studio-btn-primary studio-focus-ring shrink-0 rounded-full bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent"
        >
          {m.debug.ampBus.goToFirmwareButton}
        </button>
      {/snippet}
    </StatusBanner>
  {/if}

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <SectionCard
      headingLevel="h2"
      title={m.debug.ampBus.title}
      subtitle={m.debug.ampBus.mappingSubtitle(
        displayedDiagnostics.ampRightMasterAddr,
        displayedDiagnostics.ampLeftSlaveAddr,
      )}
      class="space-y-4 lg:col-span-7"
    >
      {#snippet icon()}
        <Cpu class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}

      {#snippet headerRight()}
        {#if effectiveRegisters.length > 0}
          <LiquidGlassSegment
            items={BUS_FILTER_ITEMS}
            value={filterBus}
            layout="fit"
            role="radiogroup"
            ariaLabel={m.debug.ampBus.busLabel}
            slotName="debug-bus-filter"
            accent="cyan"
            trackClass="rounded-full p-0.5 font-mono text-[11px] [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
            itemClass="flex items-center justify-center rounded-full px-2 py-1"
            onChange={(bus) => (filterBus = bus)}
          >
            {#snippet item({ item: entry, active })}
              <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
                {entry.id === 'all' ? m.debug.ampBus.filterAll : entry.id}
              </span>
            {/snippet}
          </LiquidGlassSegment>
        {/if}
      {/snippet}

      <!-- 受控双 ACM8625S I2C 读写表单（仅 v2-debug 启用，使用 Segmented Control 替代原生 GTK <select>） -->
      <div class="space-y-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 p-3.5">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-xs font-semibold text-studio-ink">{m.debug.ampBus.i2cFormTitle}</span>
            <PersistencePolicyControl switchId="debug_proxy" />
          </div>
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="inline-flex items-center gap-1 rounded-full border border-accent-rose/45 bg-accent-rose/10 px-2 py-0.5 text-[10px] font-medium text-accent-rose">
              <ShieldAlert class="h-3 w-3 shrink-0" />
              <span>{m.debug.ampBus.crossoverBadge}</span>
            </span>
            <InfoTip
              text={m.debug.ampBus.crossoverWarningBody}
              title={m.debug.ampBus.crossoverWarningTitle}
              testId="debug-crossover-tip"
            />
          </div>
        </div>

        <div class="space-y-2.5">
          <div>
            <span class="mb-1 block text-[11px] text-studio-muted">
              {m.debug.ampBus.busLabel}
            </span>
            <LiquidGlassSegment
              items={TARGET_BUS_ITEMS}
              value={selectedBus}
              role="radiogroup"
              ariaLabel={m.debug.ampBus.busLabel}
              slotName="debug-i2c-target-bus"
              accent="cyan"
              disabled={!displayedIsDebugTrack}
              trackClass="gap-1.5 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
              itemClass="flex items-center rounded-full px-3 py-1.5 text-left font-mono text-xs"
              onChange={(bus) => (selectedBus = bus)}
            >
              {#snippet item({ item: entry, active })}
                <span
                  class={`truncate ${
                    !displayedIsDebugTrack
                      ? 'font-semibold text-studio-disabled'
                      : active
                        ? 'font-semibold text-accent-cyan'
                        : 'text-studio-muted'
                  }`}
                >
                  {entry.id === '0x58'
                    ? m.debug.ampBus.busRightMaster
                    : m.debug.ampBus.busLeftSlave}
                </span>
              {/snippet}
            </LiquidGlassSegment>
          </div>

          <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            <div>
              <label for="i2c-page-input" class="mb-1 block text-[11px] text-studio-muted">
                {m.debug.ampBus.pageLabel}
              </label>
              <input
                id="i2c-page-input"
                type="text"
                disabled={!displayedIsDebugTrack}
                bind:value={i2cPageHex}
                oninput={() => (i2cValidationError = null)}
                class="studio-focus-ring w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel/60 disabled:text-studio-disabled"
              />
            </div>

            <div>
              <label for="i2c-reg-input" class="mb-1 block text-[11px] text-studio-muted">
                {m.debug.ampBus.regLabel}
              </label>
              <input
                id="i2c-reg-input"
                type="text"
                disabled={!displayedIsDebugTrack}
                bind:value={i2cRegHex}
                oninput={() => (i2cValidationError = null)}
                class="studio-focus-ring w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel/60 disabled:text-studio-disabled"
              />
            </div>

            <div>
              <label for="i2c-val-input" class="mb-1 block text-[11px] text-studio-muted">
                {m.debug.ampBus.valueLabel}
              </label>
              <input
                id="i2c-val-input"
                type="text"
                disabled={!displayedIsDebugTrack}
                bind:value={i2cValHex}
                oninput={() => (i2cValidationError = null)}
                class="studio-focus-ring w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel/60 disabled:text-studio-disabled"
              />
            </div>
          </div>
        </div>

        {#if i2cValidationError}
          <p
            role="alert"
            class="rounded-[var(--studio-radius-control)] border border-accent-rose/50 bg-accent-rose/10 px-2.5 py-1.5 text-xs text-accent-rose"
          >
            {i2cValidationError}
          </p>
        {/if}

        <div class="flex flex-wrap items-center justify-end gap-2">
          <button
            type="button"
            disabled={!displayedIsDebugTrack}
            onclick={() => void handleReadI2c()}
            class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-full border border-accent-cyan/50 bg-accent-cyan/12 px-3.5 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
          >
            {m.debug.ampBus.readButton}
          </button>
          <button
            type="button"
            disabled={!displayedIsDebugTrack}
            onclick={() => void handleWriteI2c()}
            class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-full border border-accent-amber/55 bg-accent-amber/15 px-3.5 py-1.5 text-xs font-semibold text-accent-amber hover:bg-accent-amber/25"
          >
            {m.debug.ampBus.writeButton}
          </button>
        </div>
      </div>

      {#if visibleRegisters.length > 0}
        <div class="overflow-x-auto rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)]">
          <table class="w-full text-left font-mono text-xs">
            <thead class="bg-studio-bg text-[11px] text-studio-subtle">
              <tr>
                <th class="whitespace-nowrap px-3 py-2">{m.debug.ampBus.columns.i2cAddress}</th>
                <th class="whitespace-nowrap px-3 py-2">{m.debug.ampBus.columns.channelRole}</th>
                <th class="whitespace-nowrap px-3 py-2">{m.debug.ampBus.columns.register}</th>
                <th class="whitespace-nowrap px-3 py-2">{m.debug.ampBus.columns.field}</th>
                <th class="whitespace-nowrap px-3 py-2">{m.debug.ampBus.columns.value}</th>
                <th class="whitespace-nowrap px-3 py-2">{m.debug.ampBus.columns.description}</th>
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
        <p class="rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 px-3.5 py-3 text-center text-xs text-studio-muted">
          {m.debug.ampBus.emptyRegistersHint}
        </p>
      {/if}
    </SectionCard>

    <SectionCard title={m.debug.hidSummary.title} class="lg:col-span-5">
      {#snippet icon()}
        <Activity class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      {#snippet headerRight()}
        <span class="shrink-0 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-0.5 font-mono text-[10px] text-studio-muted tabular-nums">
          {m.debug.hidSummary.revisionBadge(displayedRevision)}
        </span>
      {/snippet}

      <div
        data-testid="debug-kv-summary"
        class="space-y-2 overflow-x-auto rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 p-3"
      >
        <KeyValueRow
          label={m.debug.hidSummary.usbVidPid}
          value={displayedDiagnostics.usbVidPid}
        />
        <KeyValueRow
          label={m.debug.hidSummary.hidReportIdLen}
          value={m.debug.hidSummary.hidReportValue(
            displayedDiagnostics.hidReportId,
            displayedDiagnostics.hidReportLen,
          )}
          tone="cyan"
        />
        <KeyValueRow
          label={m.debug.hidSummary.rightMasterAmp}
          value={`ACM8625S @ ${displayedDiagnostics.ampRightMasterAddr}`}
        />
        <KeyValueRow
          label={m.debug.hidSummary.leftSlaveAmp}
          value={`ACM8625S @ ${displayedDiagnostics.ampLeftSlaveAddr}`}
        />
        <KeyValueRow
          label={m.debug.hidSummary.nvramOffset}
          value={m.debug.hidSummary.nvramValue(displayedDiagnostics.nvramPage0V2Offset)}
        />
        <KeyValueRow
          label={m.debug.hidSummary.fotContainerPid}
          value={`${viewI18n.formatNumber(displayedDiagnostics.fotExpectedSize)} B · ${displayedDiagnostics.romProductId}`}
        />
        <KeyValueRow
          label={m.debug.hidSummary.flashGuardLabel}
          value={displayedFlashWear
            ? m.debug.hidSummary.flashGuardLocked
            : m.debug.hidSummary.flashGuardZeroWear}
          tone={displayedFlashWear ? 'amber' : 'emerald'}
        />
      </div>

      <button
        type="button"
        onclick={() => void deviceStore.refreshSnapshot()}
        class="studio-btn-secondary studio-focus-ring flex w-full items-center justify-center gap-2 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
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
            disabled={!displayedIsDebugTrack}
            onclick={() => void handleCaptureRam()}
            class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-full border border-accent-cyan/45 bg-accent-cyan/10 px-3 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/20"
          >
            {m.debug.ampBus.captureRamButton}
          </button>
        </div>

        {#if displayedRamSnapshot}
          <div class="space-y-1.5 overflow-x-auto rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 p-2.5 font-mono text-[11px]">
            <KeyValueRow
              label={m.debug.ampBus.ramFields.capturedAt}
              value={displayedRamSnapshot.capturedAt}
            />
            <KeyValueRow
              label={m.debug.ampBus.ramFields.crc8}
              value={displayedRamSnapshot.v2CfgCrc8Hex}
              tone="emerald"
            />
            <KeyValueRow
              label={m.debug.ampBus.ramFields.flags}
              value={displayedRamSnapshot.v2FlagsHex}
              tone="amber"
            />
            <div>
              <span class="text-studio-subtle">{m.debug.ampBus.ramFields.nvramHex}</span>
              <p class="mt-0.5 break-all rounded bg-studio-surface p-1.5 text-[10px] text-studio-ink">
                {displayedRamSnapshot.nvramPage0Hex}
              </p>
            </div>
            <KeyValueRow
              label={m.debug.ampBus.ramFields.btTelemetry}
              value={m.debug.ampBus.ramBtTelemetryLine(
                decodeBtCodecLabel(displayedRamSnapshot.btCodecCode) ?? '-',
                displayedRamSnapshot.btLatencyMs !== null
                  ? String(displayedRamSnapshot.btLatencyMs)
                  : '-',
                displayedRamSnapshot.btLinkCount ?? 0,
              )}
              tone="cyan"
            />
            {#if displayedRamSnapshot.ringLogHex}
              <div class="space-y-1.5 border-t border-studio-border-soft pt-2">
                <div class="flex items-center justify-between gap-2">
                  <span class="text-studio-subtle">{m.debug.ampBus.ramFields.ringLogRaw}</span>
                  {#if displayedRamSnapshot.ringLogHead !== undefined && displayedRamSnapshot.ringLogHead !== null}
                    <span class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2 py-0.5 text-[10px] text-studio-muted">
                      {m.debug.ampBus.ramFields.ringLogHead(displayedRamSnapshot.ringLogHead)}
                    </span>
                  {/if}
                </div>
                <p class="break-all rounded-[var(--studio-radius-control)] bg-studio-surface p-1.5 text-[10px] text-studio-ink">
                  {displayedRamSnapshot.ringLogHex}
                </p>
                {#if displayedRamSnapshot.ringLogEvents && displayedRamSnapshot.ringLogEvents.length > 0}
                  <span class="block text-studio-subtle">{m.debug.ampBus.ramFields.ringLogEvents}</span>
                  <div class="space-y-1">
                    {#each displayedRamSnapshot.ringLogEvents as evt (`slot-${evt.slot}`)}
                      <div class="flex items-center justify-between gap-2 rounded-[var(--studio-radius-control)] bg-studio-surface px-2 py-1 text-[10px]">
                        <div class="flex items-center gap-1.5">
                          <span class="text-studio-subtle">#{evt.slot}</span>
                          <span class={`rounded-full border px-1.5 py-0.5 uppercase ${ringCategoryBadgeClass(evt.category)}`}>
                            {evt.category}
                          </span>
                          <span class="font-sans text-studio-ink">{ringEventLabel(evt.name)}</span>
                        </div>
                        <span class="text-studio-muted">{evt.rawHex}</span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        {:else}
          <p class="rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 p-2.5 text-[11px] text-studio-muted">
            {m.debug.ampBus.ramEmptyHint}
          </p>
        {/if}
      </div>
    </SectionCard>
  </div>

  <SectionCard title={m.debug.logs.title}>
    {#snippet icon()}
      <Terminal class="mt-0.5 h-4 w-4 text-accent-emerald" />
    {/snippet}

    {#snippet headerRight()}
      <LiquidGlassSegment
        items={LOG_LEVEL_ITEMS}
        value={logLevelFilter}
        layout="fit"
        role="radiogroup"
        ariaLabel={m.debug.logs.title}
        slotName="debug-log-level-filter"
        accent="cyan"
        trackClass="rounded-full p-0.5 font-mono text-[10.5px] [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        itemClass="flex items-center justify-center rounded-full px-2 py-0.5"
        onChange={(level) => (logLevelFilter = level)}
      >
        {#snippet item({ item: entry, active })}
          <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
            {entry.id === 'ALL' ? m.debug.logs.filterAll : entry.id}
          </span>
        {/snippet}
      </LiquidGlassSegment>

      <button
        type="button"
        onclick={() => logsStore.clear()}
        class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-xs text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
      >
        <Trash2 class="h-3.5 w-3.5" />
        <span>{m.debug.logs.clearButton}</span>
      </button>
    {/snippet}

    <div class="max-h-64 space-y-1.5 overflow-x-hidden overflow-y-auto rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg p-3 font-mono text-xs">
      {#if filteredLogEntries.length === 0}
        <p class="py-6 text-center text-studio-subtle">{m.debug.logs.emptyPrompt}</p>
      {:else}
        {#each filteredLogEntries as entry (entry.id)}
          <div class="flex flex-wrap items-baseline gap-2 leading-relaxed">
            <span class="text-studio-subtle tabular-nums">{entry.timestamp}</span>
            <span class={`rounded-full border px-1.5 py-0.5 text-[10px] ${levelBadgeClass(entry.level)}`}>
              {entry.level}
            </span>
            <span class="text-accent-cyan">[{entry.source}]</span>
            <span class="text-studio-ink">{entry.message}</span>
          </div>
        {/each}
      {/if}
    </div>
  </SectionCard>
</PageContainer>
