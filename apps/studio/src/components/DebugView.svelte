<script lang="ts">
import {
  Activity,
  Cpu,
  Database,
  Download,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Trash2,
  Usb,
  Wrench,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { decodeBtCodecLabel, I2C_LIMITS } from '../lib/constants';
import { debugStore, deviceStore, logsStore } from '../lib/stores';
import type { I2cRegisterSnapshot } from '../lib/types';
import { downloadTextFile } from '../lib/utils/file-download';
import { parseStrictHexByte } from '../lib/validation';
import { createActiveGate, useViewActive, useViewI18n } from '../lib/view-active-context';
import PersistencePolicyControl from './PersistencePolicyControl.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import {
  AppModal,
  InfoTip,
  KeyValueRow,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  StatusBanner,
} from './ui';

type DebugBusFilter = 'all' | '0x58' | '0x5C';
type DebugTargetBus = '0x58' | '0x5C';
type DebugLogLevelFilter = 'ALL' | 'INFO' | 'WARN' | 'I2C' | 'USB' | 'BLE';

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
  { id: 'BLE' },
];
const SAFE_READ_PRESETS: ReadonlyArray<{ label: string; pageHex: string; regHex: string }> = [
  { label: 'P00:0x0F', pageHex: '0x00', regHex: '0x0F' },
  { label: 'P04:0x7C', pageHex: '0x04', regHex: '0x7C' },
  { label: 'P06:0xB0', pageHex: '0x06', regHex: '0xB0' },
];

let filterBus = $state<'all' | '0x58' | '0x5C'>('all');
let logLevelFilter = $state<DebugLogLevelFilter>('ALL');
let previewRegisters = $state<readonly I2cRegisterSnapshot[]>([]);

// 受控双 ACM8625S I2C 表单状态（默认留空，杜绝危险预填写入值误触）
let selectedBus = $state<'0x58' | '0x5C'>('0x58');
let i2cPageHex = $state('');
let i2cRegHex = $state('');
let i2cValHex = $state('');
let i2cValidationError = $state<string | null>(null);
let pendingWriteConfirm = $state<{
  bus: '0x58' | '0x5C';
  page: number;
  reg: number;
  value: number;
  pageHex: string;
  regHex: string;
  valueHex: string;
} | null>(null);
let writeSubmitting = $state(false);

const isViewActive = useViewActive();
const gate = createActiveGate(isViewActive);
const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

onMount(() => {
  if ((import.meta.env.DEV || __MM3A_DEV_BUNDLE__) && deviceStore.isPreviewMode) {
    void import('../lib/defaults').then(({ DEV_MOCK_I2C_REGISTERS }) => {
      previewRegisters = DEV_MOCK_I2C_REGISTERS;
    });
  }
  if (deviceStore.canUseUsbDebug) void debugStore.refreshDebugAgentArmed();
});

let displayedRevision = $derived.by(gate(() => deviceStore.snapshot.revision));
let displayedDiagnostics = $derived.by(gate(() => deviceStore.snapshot.diagnostics));
let displayedFlashWear = $derived.by(gate(() => deviceStore.flashWearOnPreGain));
let displayedIsDebugTrack = $derived.by(gate(() => deviceStore.isDebugTrack));
let displayedIsPureBle = $derived(deviceStore.isPureBleConnection);
let displayedCanUseUsbDebug = $derived(
  displayedIsDebugTrack && !displayedIsPureBle && !deviceStore.isOtaLocked,
);
let displayedRamSnapshot = $derived.by(gate(() => debugStore.ramSnapshot));
let effectiveRegisters = $derived.by(
  gate(() => (debugStore.registers.length > 0 ? debugStore.registers : previewRegisters)),
);
let visibleRegisters = $derived(
  filterBus === 'all'
    ? effectiveRegisters
    : effectiveRegisters.filter((item) => item.busAddress === filterBus),
);
let filteredLogEntries = $derived.by(
  gate(() =>
    logLevelFilter === 'ALL'
      ? logsStore.entries
      : logsStore.entries.filter((entry) => entry.level === logLevelFilter),
  ),
);

async function handleReadI2c(): Promise<void> {
  if (!displayedCanUseUsbDebug) return;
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
  if (entry) i2cValHex = entry.valueHex;
}

async function handleSafeReadPreset(pageHex: string, regHex: string): Promise<void> {
  i2cPageHex = pageHex;
  i2cRegHex = regHex;
  i2cValHex = '';
  i2cValidationError = null;
  if (displayedCanUseUsbDebug) await handleReadI2c();
}

function requestWriteI2c(): void {
  if (!displayedCanUseUsbDebug) return;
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
  const fmt = (n: number) => `0x${n.toString(16).toUpperCase().padStart(2, '0')}`;
  pendingWriteConfirm = {
    bus: selectedBus,
    page,
    reg,
    value,
    pageHex: fmt(page),
    regHex: fmt(reg),
    valueHex: fmt(value),
  };
}

// 切离 v2-debug、USB 断连或进入 OTA 锁定时立即关闭已打开的原始 I2C 写入确认弹窗，杜绝过时确认触发硬件写入。
$effect(() => {
  if (!displayedCanUseUsbDebug && !writeSubmitting && pendingWriteConfirm !== null) {
    pendingWriteConfirm = null;
  }
});

async function confirmWriteI2c(): Promise<void> {
  const req = pendingWriteConfirm;
  if (!req || writeSubmitting) return;
  if (!displayedCanUseUsbDebug || deviceStore.isOtaLocked) {
    pendingWriteConfirm = null;
    return;
  }
  writeSubmitting = true;
  try {
    await debugStore.writeAcmI2cRegister(req.bus, req.page, req.reg, req.value);
    pendingWriteConfirm = null;
  } finally {
    writeSubmitting = false;
  }
}

function handleExportLogs(): void {
  if (filteredLogEntries.length === 0) return;
  const lines = filteredLogEntries.map(
    (entry) => `${entry.timestamp} [${entry.level}] [${entry.source}] ${entry.message}`,
  );
  const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
  downloadTextFile(
    `${lines.join('\n')}\n`,
    `mm3a-debug-logs-${stamp}.txt`,
    'text/plain;charset=utf-8',
  );
}

function levelBadgeClass(level: string): string {
  if (level === 'WARN') return 'bg-accent-amber/15 text-accent-amber border-accent-amber/40';
  if (level === 'I2C' || level === 'BLE')
    return 'bg-accent-cyan/15 text-accent-cyan border-accent-cyan/40';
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
          onclick={() => deviceStore.navigateSection('firmware')}
          class="studio-btn-primary studio-focus-ring shrink-0 rounded-full bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent"
        >
          {m.debug.ampBus.goToFirmwareButton}
        </button>
      {/snippet}
    </StatusBanner>
  {:else if displayedIsPureBle}
    <StatusBanner
      variant="info"
      compact
      title={m.debug.ampBus.pureBleRequiresUsbTitle}
      testId="debug-pure-ble-usb-banner"
    >
      {#snippet icon()}
        <Usb class="mt-0.5 h-4 w-4 text-accent-cyan" />
      {/snippet}
      <p>{m.debug.ampBus.pureBleRequiresUsbBody}</p>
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

      <!-- 受控双 ACM8625S I2C 读写表单（仅 USB 连接下的 v2-debug 启用） -->
      <div class="space-y-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 p-3.5">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-xs font-semibold text-studio-ink">{m.debug.ampBus.i2cFormTitle}</span>
            <PersistencePolicyControl switchId="debug_proxy" />
            <span
              data-testid="debug-agent-armed-badge"
              class={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-semibold ${
                debugStore.debugAgentArmed
                  ? 'border-accent-emerald/50 bg-accent-emerald/14 text-accent-emerald'
                  : 'border-studio-border bg-studio-surface text-studio-muted'
              }`}
            >
              <ShieldCheck class="h-3 w-3 shrink-0" />
              <span>
                {debugStore.debugAgentArmed
                  ? m.debug.ampBus.agentArmedBadge
                  : m.debug.ampBus.agentDisarmedBadge}
              </span>
            </span>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <div class="inline-flex items-center gap-1.5 text-[11px] text-studio-muted">
              <span>{m.debug.ampBus.agentArmSwitchLabel}</span>
              <StudioSwitch
                checked={debugStore.debugAgentArmed}
                disabled={!displayedCanUseUsbDebug || debugStore.armingBusy}
                label={m.debug.ampBus.agentArmSwitchAria}
                onChange={(next) => void debugStore.setDebugAgentArmed(next)}
              />
            </div>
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
              disabled={!displayedCanUseUsbDebug}
              trackClass="gap-1.5 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
              itemClass="flex items-center justify-center rounded-full px-3 py-1.5 text-center font-mono text-xs"
              onChange={(bus) => (selectedBus = bus)}
            >
              {#snippet item({ item: entry, active })}
                <span
                  class={`truncate ${
                    !displayedCanUseUsbDebug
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

          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-[10.5px] text-studio-subtle">{m.debug.ampBus.safeReadPresetsLabel}</span>
            {#each SAFE_READ_PRESETS as preset (preset.label)}
              <button
                type="button"
                disabled={!displayedCanUseUsbDebug}
                onclick={() => void handleSafeReadPreset(preset.pageHex, preset.regHex)}
                class="studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-0.5 font-mono text-[10.5px] text-accent-cyan hover:border-accent-cyan/60 hover:bg-accent-cyan/10"
              >
                {preset.label}
              </button>
            {/each}
          </div>

          <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            <div>
              <label for="i2c-page-input" class="mb-1 block text-[11px] text-studio-muted">
                {m.debug.ampBus.pageLabel}
              </label>
              <input
                id="i2c-page-input"
                type="text"
                placeholder="0x00"
                disabled={!displayedCanUseUsbDebug}
                bind:value={i2cPageHex}
                oninput={() => (i2cValidationError = null)}
                class="studio-focus-ring w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel/60 disabled:text-studio-disabled"
              />
            </div>

            <div>
              <label for="i2c-reg-input" class="mb-1 block text-[11px] text-studio-muted">
                {m.debug.ampBus.regLabel}
              </label>
              <input
                id="i2c-reg-input"
                type="text"
                placeholder="0x0F"
                disabled={!displayedCanUseUsbDebug}
                bind:value={i2cRegHex}
                oninput={() => (i2cValidationError = null)}
                class="studio-focus-ring w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel/60 disabled:text-studio-disabled"
              />
            </div>

            <div>
              <label for="i2c-val-input" class="mb-1 block text-[11px] text-studio-muted">
                {m.debug.ampBus.valueLabel}
              </label>
              <input
                id="i2c-val-input"
                type="text"
                placeholder="0x00"
                disabled={!displayedCanUseUsbDebug}
                bind:value={i2cValHex}
                oninput={() => (i2cValidationError = null)}
                class="studio-focus-ring w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-2.5 py-1.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle disabled:cursor-not-allowed disabled:border-studio-border-soft disabled:bg-studio-panel/60 disabled:text-studio-disabled"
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
            data-testid="debug-i2c-read-btn"
            disabled={!displayedCanUseUsbDebug}
            onclick={() => void handleReadI2c()}
            class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-full border border-accent-cyan/50 bg-accent-cyan/12 px-3.5 py-1.5 text-xs font-medium text-accent-cyan hover:bg-accent-cyan/20"
          >
            {m.debug.ampBus.readButton}
          </button>
          <button
            type="button"
            data-testid="debug-i2c-write-btn"
            disabled={!displayedCanUseUsbDebug}
            onclick={requestWriteI2c}
            class="studio-btn-glass studio-focus-ring studio-disabled-surface rounded-full border border-accent-amber/55 bg-accent-amber/15 px-3.5 py-1.5 text-xs font-semibold text-accent-amber hover:bg-accent-amber/25"
          >
            {m.debug.ampBus.writeButton}
          </button>
        </div>
      </div>

      {#if visibleRegisters.length > 0}
        <div
          data-testid="debug-register-table-wrap"
          class="overflow-x-auto rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)]"
        >
          <table class="w-full table-auto text-left font-mono text-[11px] leading-snug">
            <thead class="bg-studio-bg text-[10.5px] text-studio-subtle">
              <tr>
                <th class="py-2 pr-1.5 pl-2.5 whitespace-nowrap">{m.debug.ampBus.columns.i2cAddress}</th>
                <th class="px-1.5 py-2 whitespace-nowrap">{m.debug.ampBus.columns.page}</th>
                <th class="px-1.5 py-2 whitespace-nowrap">{m.debug.ampBus.columns.register}</th>
                <th class="px-1.5 py-2 whitespace-nowrap">{m.debug.ampBus.columns.channelRole}</th>
                <th class="px-1.5 py-2 whitespace-nowrap">{m.debug.ampBus.columns.field}</th>
                <th class="px-1.5 py-2 whitespace-nowrap">{m.debug.ampBus.columns.value}</th>
                <th class="py-2 pr-2.5 pl-1.5">{m.debug.ampBus.columns.description}</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-studio-border-soft bg-studio-surface">
              {#each visibleRegisters as reg (`${reg.busAddress}:${reg.pageHex ?? '0x00'}:${reg.regHex}`)}
                <tr class="align-top hover:bg-studio-elevated/40">
                  <td class="py-2 pr-1.5 pl-2.5 whitespace-nowrap text-accent-cyan">{reg.busAddress}</td>
                  <td class="px-1.5 py-2 whitespace-nowrap text-studio-muted">{reg.pageHex ?? '0x00'}</td>
                  <td class="px-1.5 py-2 whitespace-nowrap text-accent-amber">{reg.regHex}</td>
                  <td class="px-1.5 py-2 font-sans break-words text-studio-muted">{reg.channelLabel}</td>
                  <td class="px-1.5 py-2 break-words text-studio-ink">{reg.name}</td>
                  <td class="px-1.5 py-2 whitespace-nowrap font-semibold text-studio-ink">{reg.valueHex}</td>
                  <td class="min-w-[120px] py-2 pr-2.5 pl-1.5 font-sans break-words text-studio-muted">{reg.decoded}</td>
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
            data-testid="debug-capture-ram-btn"
            disabled={!displayedCanUseUsbDebug}
            onclick={() => void debugStore.readRamSnapshot()}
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
              <p class="mt-0.5 break-all rounded-[var(--studio-radius-control)] bg-studio-surface p-1.5 text-[10px] text-studio-ink">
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
        data-testid="debug-export-logs-btn"
        disabled={filteredLogEntries.length === 0}
        onclick={handleExportLogs}
        class="studio-btn-secondary studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-xs text-studio-muted hover:border-studio-muted/45 hover:text-studio-ink"
      >
        <Download class="h-3.5 w-3.5 text-accent-cyan" />
        <span>{m.debug.logs.exportButton}</span>
      </button>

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

<AppModal
  open={pendingWriteConfirm !== null}
  onOpenChange={(next) => {
    if (!next && !writeSubmitting) pendingWriteConfirm = null;
  }}
  title={m.debug.ampBus.writeConfirmTitle}
  subtitle={m.debug.ampBus.writeConfirmSubtitle}
  tone="danger"
  closeDisabled={writeSubmitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-amber" />
  {/snippet}

  {#if pendingWriteConfirm}
    <div class="space-y-1.5 rounded-[var(--studio-radius-inner)] border border-accent-amber/40 bg-accent-amber/8 p-3 font-mono text-xs text-studio-ink">
      <KeyValueRow label={m.debug.ampBus.busLabel} value={pendingWriteConfirm.bus} tone="cyan" />
      <KeyValueRow label={m.debug.ampBus.columns.page} value={pendingWriteConfirm.pageHex} />
      <KeyValueRow label={m.debug.ampBus.columns.register} value={pendingWriteConfirm.regHex} tone="amber" />
      <KeyValueRow label={m.debug.ampBus.columns.value} value={pendingWriteConfirm.valueHex} />
    </div>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      disabled={writeSubmitting}
      onclick={() => (pendingWriteConfirm = null)}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      data-testid="debug-i2c-write-confirm-btn"
      disabled={writeSubmitting || !displayedCanUseUsbDebug}
      onclick={() => void confirmWriteI2c()}
      class="studio-btn-primary studio-focus-ring studio-disabled-accent rounded-full border border-transparent bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
    >
      {m.debug.ampBus.writeConfirmAction}
    </button>
  {/snippet}
</AppModal>
