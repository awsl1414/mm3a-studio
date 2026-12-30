<script lang="ts">
import {
  AlertCircle,
  ArrowLeftRight,
  AudioLines,
  Bluetooth,
  Gamepad2,
  PowerOff,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Trash2,
  Volume2,
  VolumeX,
  Waves,
  WifiOff,
} from '@lucide/svelte';
import {
  EQ_PRESETS,
  INPUT_SOURCES,
  LR_BALANCE_LIMITS,
  PEQ_LIMITS,
  volumeStepToDb,
} from '../lib/constants';
import { formatCommandError } from '../lib/i18n';
import { deviceStore, i18nStore } from '../lib/stores';
import AcousticAssistantSlot from './AcousticAssistantSlot.svelte';
import LinuxUsbAuthCard from './LinuxUsbAuthCard.svelte';
import PersistencePolicyControl from './PersistencePolicyControl.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import {
  AppModal,
  LiquidCardSelector,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  SettingRow,
  StatusBanner,
  StudioSlider,
} from './ui';
import VolumeStepControls from './VolumeStepControls.svelte';
import VuMeter from './VuMeter.svelte';

const quickEqItems = EQ_PRESETS.map((preset) => ({ id: preset.id }));

let showPowerOffConfirmModal = $state(false);
let powerOffRiskChecked = $state(false);
let powerOffSubmitting = $state(false);
let powerOffModalError = $state<string | null>(null);

function openPowerOffConfirm(): void {
  if (!deviceStore.canTriggerDangerPowerOff) return;
  powerOffRiskChecked = false;
  powerOffModalError = null;
  showPowerOffConfirmModal = true;
}

function handlePowerOffOpenChange(open: boolean): void {
  if (powerOffSubmitting) return;
  showPowerOffConfirmModal = open;
  if (!open) {
    powerOffRiskChecked = false;
    powerOffModalError = null;
  }
}

async function confirmClearBtAndPowerOff(): Promise<void> {
  if (!powerOffRiskChecked || powerOffSubmitting) return;
  powerOffSubmitting = true;
  powerOffModalError = null;
  try {
    const ok = await deviceStore.clearBtPairAndPowerOff(true);
    if (ok) {
      showPowerOffConfirmModal = false;
      powerOffRiskChecked = false;
    } else if (deviceStore.lastError) {
      powerOffModalError = formatCommandError(deviceStore.lastError, m, i18nStore.locale);
    }
  } finally {
    powerOffSubmitting = false;
  }
}

function handleVolumeInput(value: number): void {
  deviceStore.previewMasterVolume(value);
}

function handleVolumeCommit(value: number): void {
  void deviceStore.commitMasterVolume(value);
}

function handleBalanceInput(value: number): void {
  deviceStore.previewLrBalance(value);
}

function handleBalanceCommit(value: number): void {
  void deviceStore.setLrBalance(value);
}

let m = $derived(i18nStore.m);
let activeInputCopy = $derived(m.common.inputs[deviceStore.snapshot.inputSource]);
let linuxUsbStatus = $derived(deviceStore.linuxUsbPermission);
let linuxUsbDenied = $derived(
  Boolean(linuxUsbStatus?.supported && linuxUsbStatus.state === 'permission_denied'),
);
let linuxUsbRuleMissing = $derived(
  Boolean(linuxUsbStatus?.supported && linuxUsbStatus.state === 'rule_missing'),
);

let inputSourceItems = $derived(
  INPUT_SOURCES.map((source) => ({
    ...source,
    ...m.common.inputs[source.id],
  })),
);
let displayedVolumeDb = $derived(volumeStepToDb(deviceStore.displayedVolume));
let displayedVolumePercent = $derived(
  Math.round(
    (deviceStore.displayedVolume / Math.max(1, deviceStore.snapshot.masterVolumeMax)) * 100,
  ),
);
</script>

<PageContainer>
  <div class="md:hidden">
    <AcousticAssistantSlot bubblePlacement="bottom" />
  </div>

  {#if !deviceStore.isOnline}
    {#if linuxUsbDenied}
      <LinuxUsbAuthCard variant="inline" onRetry={() => void deviceStore.refreshSnapshot()} />
    {:else}
      <StatusBanner variant="offline" title={m.console.offlineGuide.title}>
        {#snippet icon()}
          <div class="flex h-10 w-10 items-center justify-center rounded-xl border border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan">
            <WifiOff class="h-5 w-5" />
          </div>
        {/snippet}

        <p>{m.console.offlineGuide.body}</p>

        {#snippet action()}
          {#if linuxUsbRuleMissing}
            <button
              type="button"
              onclick={() => (deviceStore.activeSection = 'settings')}
              class="inline-flex items-center justify-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
            >
              <ShieldCheck class="h-3.5 w-3.5 text-accent-cyan" />
              <span>{m.console.offlineGuide.linuxRuleMissingButton}</span>
            </button>
          {/if}

          <button
            type="button"
            onclick={() => void deviceStore.refreshSnapshot()}
            class="inline-flex items-center justify-center gap-2 rounded-xl bg-accent-amber px-3.5 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
          >
            <RefreshCw class="h-3.5 w-3.5" />
            <span>{m.console.offlineGuide.retryButton}</span>
          </button>
        {/snippet}
      </StatusBanner>
    {/if}
  {/if}

  <SectionCard
    headingLevel="h2"
    title={m.console.inputMatrix.title}
    subtitle={m.console.inputMatrix.subtitle}
  >
    {#snippet titleBadge()}
      {#if deviceStore.isOnline && !deviceStore.canSwitchInput}
        <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] font-medium text-accent-amber">
          {m.common.requiresTrack.v2Lite}
        </span>
      {/if}
    {/snippet}

    {#snippet headerRight()}
      <span class="rounded-lg border border-studio-border bg-studio-bg px-2.5 py-1 font-mono text-xs text-studio-muted">
        {deviceStore.isOnline
          ? m.console.inputMatrix.currentBadge(deviceStore.activeInputMeta.shortLabel, activeInputCopy.ledName)
          : m.common.connection.disconnected}
      </span>
    {/snippet}

    <LiquidCardSelector
      items={inputSourceItems}
      value={deviceStore.isOnline ? deviceStore.snapshot.inputSource : null}
      disabled={!deviceStore.canSwitchInput}
      accent="amber"
      columnsClass="grid-cols-2 sm:grid-cols-3 lg:grid-cols-5"
      cardClass="items-start p-3 text-left"
      ariaLabel={m.console.inputMatrix.title}
      slotName="console-input-matrix"
      onSelect={(_, source) => void deviceStore.setInputSource(source.id)}
    >
      {#snippet renderItem(source, _selected, itemDisabled)}
        <div class="mb-2 flex w-full items-center justify-between">
          <span
            class={`h-2.5 w-2.5 rounded-full ring-1 ring-studio-border/80 ${source.ledDotClass}`}
          ></span>
          <span
            class={`font-mono text-[10px] ${
              itemDisabled ? 'text-studio-disabled' : 'text-studio-subtle'
            }`}
          >
            {source.ledName}
          </span>
        </div>
        <span
          class={`text-sm font-semibold ${
            itemDisabled ? 'text-studio-disabled' : 'text-studio-ink'
          }`}
        >
          {source.label}
        </span>
        <span
          class={`mt-0.5 line-clamp-1 text-[11px] leading-snug ${
            itemDisabled ? 'text-studio-disabled' : 'text-studio-muted'
          }`}
        >
          {source.description}
        </span>
      {/snippet}
    </LiquidCardSelector>
  </SectionCard>

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-12">
    <SectionCard title={m.console.gainAndImage.title} class="lg:col-span-7">
      {#snippet icon()}
        <Volume2 class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      {#snippet headerRight()}
        <button
          type="button"
          disabled={!deviceStore.canControlMasterVolume}
          onclick={() => void deviceStore.toggleMute()}
          class={`studio-focus-ring studio-disabled-surface inline-flex min-h-9 items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors active:scale-[0.98] ${
            deviceStore.snapshot.muted && deviceStore.canControlMasterVolume
              ? 'border-accent-rose/60 bg-accent-rose/15 text-accent-rose'
              : 'border-studio-border bg-studio-surface text-studio-ink hover:border-studio-muted/45 hover:bg-studio-elevated'
          }`}
        >
          {#if deviceStore.snapshot.muted}
            <VolumeX class="h-3.5 w-3.5" />
            <span>{m.console.gainAndImage.mutedAction}</span>
          {:else}
            <Volume2 class="h-3.5 w-3.5" />
            <span>{m.console.gainAndImage.muteAction}</span>
          {/if}
        </button>
      {/snippet}

      {#if deviceStore.showStockFlashGuard}
        <StatusBanner
          variant="danger"
          compact
          title={m.console.gainAndImage.flashGuardTitle}
        >
          {#snippet icon()}
            <ShieldAlert class="mt-0.5 h-4 w-4 text-accent-rose" />
          {/snippet}

          <p>{m.console.gainAndImage.flashGuardBody}</p>

          {#snippet action()}
            <button
              type="button"
              onclick={() => (deviceStore.activeSection = 'firmware')}
              class="shrink-0 rounded-lg bg-accent-amber px-2.5 py-1.5 text-[11px] font-semibold text-studio-on-accent hover:opacity-90"
            >
              {m.console.gainAndImage.upgradeToV2Lite}
            </button>
          {/snippet}
        </StatusBanner>
      {:else if deviceStore.isV2LiteUacVolumeOnly}
        <StatusBanner
          variant="info"
          compact
          title={m.console.gainAndImage.v2LiteUacTitle}
        >
          {#snippet icon()}
            <Volume2 class="mt-0.5 h-4 w-4 text-accent-cyan" />
          {/snippet}

          <p>{m.console.gainAndImage.v2LiteUacBody}</p>

          {#snippet action()}
            <button
              type="button"
              onclick={() => (deviceStore.activeSection = 'firmware')}
              class="shrink-0 rounded-lg bg-accent-cyan px-2.5 py-1.5 text-[11px] font-semibold text-studio-on-accent hover:opacity-90"
            >
              {m.console.gainAndImage.upgradeToV2Full}
            </button>
          {/snippet}
        </StatusBanner>
      {/if}

      <div class="rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4">
        <div class="mb-2 flex items-baseline justify-between gap-2">
          <span class="text-xs text-studio-muted">
            {m.console.gainAndImage.masterVolumeLabel(PEQ_LIMITS.MASTER_VOL_MAX)}
          </span>
          <div class="flex shrink-0 items-baseline gap-2 font-mono tabular-nums">
            <span class="min-w-[4.75rem] text-right text-2xl font-bold text-studio-ink">
              {#if !deviceStore.isOnline}
                --
              {:else if deviceStore.showStockFlashGuard || deviceStore.isV2LiteUacVolumeOnly}
                {m.common.states.locked}
              {:else if deviceStore.snapshot.muted}
                {m.common.states.mute}
              {:else}
                {displayedVolumePercent}%
              {/if}
            </span>
            <span class="min-w-[6.75rem] text-right text-xs text-accent-amber">
              {deviceStore.displayedVolume}/{deviceStore.snapshot.masterVolumeMax} · {displayedVolumeDb.toFixed(1)} dB
            </span>
          </div>
        </div>
        <StudioSlider
          min={0}
          max={PEQ_LIMITS.MASTER_VOL_MAX}
          step={1}
          disabled={!deviceStore.canControlMasterVolume}
          value={deviceStore.displayedVolume}
          ariaLabel={m.console.gainAndImage.masterVolumeAriaLabel}
          accentColor="var(--color-accent-amber)"
          onpointerdown={() => deviceStore.beginVolumeDrag()}
          onpointerup={() => void deviceStore.endVolumeDrag()}
          onpointercancel={() => void deviceStore.endVolumeDrag()}
          oninput={handleVolumeInput}
          onchange={handleVolumeCommit}
        />
        <div class="mt-1.5 flex justify-between font-mono text-[10px] text-studio-subtle tabular-nums">
          <span>-45.0 dB (0)</span>
          <span>-33.8 dB (4)</span>
          <span>-22.5 dB (8)</span>
          <span>-11.3 dB (12)</span>
          <span>0.0 dB (16)</span>
        </div>
        <div class="mt-3">
          <VolumeStepControls />
        </div>
      </div>

      <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/70 p-4">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2">
            <SlidersHorizontal class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-medium text-studio-ink">{m.console.gainAndImage.lrBalanceLabel}</span>
            <PersistencePolicyControl
              switchId="lr_balance"
              disabled={!deviceStore.canControlBalanceAndMono}
            />
            {#if deviceStore.isOnline && !deviceStore.canControlBalanceAndMono}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          </div>
          <div class="flex shrink-0 items-center gap-2 font-mono text-xs tabular-nums">
            <span class="min-w-[6.75rem] text-right text-accent-cyan">
              {deviceStore.displayedBalanceDb === 0
                ? m.console.gainAndImage.lrBalanceCenter
                : `${deviceStore.displayedBalanceDb > 0 ? 'R +' : 'L '}${deviceStore.displayedBalanceDb.toFixed(2)} dB`}
            </span>
            <button
              type="button"
              disabled={deviceStore.displayedBalanceDb === 0 || !deviceStore.canControlBalanceAndMono}
              onclick={() => void deviceStore.setLrBalance(0)}
              class={`rounded border border-studio-border px-1.5 py-0.5 text-[10px] text-studio-muted transition-opacity hover:text-studio-ink ${
                deviceStore.displayedBalanceDb !== 0 && deviceStore.canControlBalanceAndMono
                  ? 'opacity-100'
                  : 'pointer-events-none invisible opacity-0'
              }`}
            >
              {m.console.gainAndImage.lrBalanceReset}
            </button>
          </div>
        </div>

        <StudioSlider
          min={LR_BALANCE_LIMITS.MIN_DB}
          max={LR_BALANCE_LIMITS.MAX_DB}
          step={LR_BALANCE_LIMITS.STEP_DB}
          disabled={!deviceStore.canControlBalanceAndMono}
          value={deviceStore.displayedBalanceDb}
          ariaLabel={m.console.gainAndImage.lrBalanceAriaLabel}
          accentColor="var(--color-accent-cyan)"
          bipolarCenter={0}
          onpointerdown={() => deviceStore.beginBalanceDrag()}
          onpointerup={() => void deviceStore.endBalanceDrag()}
          onpointercancel={() => void deviceStore.endBalanceDrag()}
          oninput={handleBalanceInput}
          onchange={handleBalanceCommit}
        />

        <SettingRow
          surface="plain"
          title={m.console.gainAndImage.monoDownmixTitle}
          description={m.console.gainAndImage.monoDownmixDesc}
          class="border-t border-studio-border-soft pt-3"
        >
          {#snippet badge()}
            <PersistencePolicyControl switchId="mono_downmix" />
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={deviceStore.snapshot.monoDownmix}
              disabled={!deviceStore.canControlBalanceAndMono}
              label={m.console.gainAndImage.monoDownmixAriaLabel}
              onChange={() => void deviceStore.toggleMonoDownmix()}
            />
          {/snippet}
        </SettingRow>
      </div>
    </SectionCard>

    <SectionCard
      title={m.console.quickToggles.title}
      class="flex flex-col justify-between lg:col-span-5"
    >
      {#snippet icon()}
        <AudioLines class="mt-0.5 h-4 w-4 text-accent-amber" />
      {/snippet}

      <div class="space-y-3">
        <SettingRow
          title={m.console.quickToggles.lrSwapTitle}
          description={deviceStore.capabilities.supports_hid_lr_reverse
            ? m.console.quickToggles.lrSwapDescHid
            : m.console.quickToggles.lrSwapDescBle}
        >
          {#snippet icon()}
            <ArrowLeftRight class="h-4 w-4 text-accent-cyan" />
          {/snippet}
          {#snippet badge()}
            <PersistencePolicyControl
              switchId="lr_reverse"
              disabled={!deviceStore.canReverseLr}
            />
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={deviceStore.snapshot.lrReverse}
              disabled={!deviceStore.canReverseLr}
              label={m.console.quickToggles.lrSwapAriaLabel}
              onChange={() => void deviceStore.toggleLrReverse()}
            />
          {/snippet}
        </SettingRow>

        <SettingRow
          title={m.console.quickToggles.btGameTitle}
          description={m.console.quickToggles.btGameDesc}
        >
          {#snippet icon()}
            <Gamepad2 class="h-4 w-4 text-accent-amber" />
          {/snippet}
          {#snippet badge()}
            <PersistencePolicyControl
              switchId="bt_game_mode"
              disabled={!deviceStore.canControlBtGameMode}
            />
            {#if deviceStore.isOnline && !deviceStore.canControlBtGameMode}
              <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
                {m.common.requiresTrack.v2Full}
              </span>
            {/if}
          {/snippet}
          {#snippet control()}
            <StudioSwitch
              checked={deviceStore.snapshot.btGameMode}
              disabled={!deviceStore.canControlBtGameMode}
              label={m.console.quickToggles.btGameAriaLabel}
              onChange={() => void deviceStore.toggleBtGameMode()}
            />
          {/snippet}
        </SettingRow>
      </div>

      <div class="rounded-xl border border-studio-border-soft bg-studio-bg/70 p-3.5">
        <div class="mb-2.5 flex items-center justify-between">
          <div class="flex items-center gap-1.5">
            <Waves class="h-3.5 w-3.5 text-accent-cyan" />
            <span class="text-xs font-semibold text-studio-ink">{m.console.quickToggles.quickEqTitle}</span>
          </div>
          <button
            type="button"
            onclick={() => (deviceStore.activeSection = 'eq_community')}
            class="text-[11px] text-accent-amber hover:underline"
          >
            {m.console.quickToggles.openPeqLink}
          </button>
        </div>

        <LiquidGlassSegment
          items={quickEqItems}
          value={deviceStore.isOnline ? deviceStore.snapshot.eqPreset : null}
          layout="wrap"
          role="radiogroup"
          ariaLabel={m.console.quickToggles.quickEqTitle}
          slotName="console-quick-eq"
          accent="cyan"
          disabled={!deviceStore.canSwitchEqPreset}
          trackClass="gap-1 p-1"
          itemClass="flex items-center justify-center rounded-lg px-2.5 py-1.5 text-xs font-medium"
          onChange={(next) => void deviceStore.setEqPreset(next)}
        >
          {#snippet item({ item: entry, active })}
            <span
              class={!deviceStore.canSwitchEqPreset
                ? 'text-studio-disabled'
                : active
                  ? 'text-accent-cyan'
                  : 'text-studio-muted'}
            >
              {m.common.eqPresets[entry.id].label}
            </span>
          {/snippet}
        </LiquidGlassSegment>
      </div>
    </SectionCard>
  </div>

  <VuMeter />

  <SectionCard title={m.console.btControls.title} subtitle={m.console.btControls.subtitle}>
    {#snippet icon()}
      <Bluetooth class="mt-0.5 h-4 w-4 text-led-bt" />
    {/snippet}

    {#snippet titleBadge()}
      {#if deviceStore.isOnline && !deviceStore.canUseBtAdvanced}
        <span class="rounded border border-accent-amber/40 bg-accent-amber/10 px-1.5 py-0.5 text-[10px] text-accent-amber">
          {m.common.requiresTrack.v2Full}
        </span>
      {/if}
    {/snippet}

    {#snippet headerRight()}
      <button
        type="button"
        disabled={!deviceStore.canUseBtAdvanced}
        onclick={() => void deviceStore.btEnterPairing()}
        class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink transition-colors hover:border-studio-muted/45 hover:bg-studio-elevated active:scale-[0.98]"
      >
        <Bluetooth class="h-3.5 w-3.5 text-led-bt" />
        <span>{m.console.btControls.enterPairingButton}</span>
      </button>

      <button
        type="button"
        disabled={!deviceStore.canUseBtAdvanced}
        onclick={() => void deviceStore.btClearPdl()}
        class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted transition-colors hover:border-studio-muted/45 hover:text-studio-ink active:scale-[0.98]"
      >
        <Trash2 class="h-3.5 w-3.5 text-accent-amber" />
        <span>{m.console.btControls.clearPdlButton}</span>
      </button>

      <button
        type="button"
        disabled={!deviceStore.canTriggerDangerPowerOff}
        onclick={openPowerOffConfirm}
        class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-xl border border-accent-rose/55 bg-accent-rose/12 px-3 py-1.5 text-xs font-semibold text-accent-rose transition-colors hover:bg-accent-rose/20 active:scale-[0.98]"
      >
        <PowerOff class="h-3.5 w-3.5" />
        <span>{m.console.btControls.dangerPowerOffButton}</span>
        <span class="rounded bg-accent-rose/20 px-1.5 py-0.5 font-mono text-[10px]">
          {m.console.btControls.dangerBadge}
        </span>
      </button>
    {/snippet}
  </SectionCard>
</PageContainer>

<AppModal
  open={showPowerOffConfirmModal}
  onOpenChange={handlePowerOffOpenChange}
  title={m.console.btControls.confirmModalTitle}
  subtitle={m.console.btControls.confirmModalBody}
  tone="danger"
  closeDisabled={powerOffSubmitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-rose" />
  {/snippet}

  <label class="flex cursor-pointer items-start gap-2.5 rounded-xl border border-accent-rose/35 bg-accent-rose/8 p-3 text-xs text-studio-ink">
    <input
      type="checkbox"
      disabled={powerOffSubmitting}
      checked={powerOffRiskChecked}
      onchange={(e) => (powerOffRiskChecked = (e.currentTarget as HTMLInputElement).checked)}
      class="mt-0.5 h-4 w-4 accent-[#e11d48]"
    />
    <span>{m.console.btControls.confirmCheckboxLabel}</span>
  </label>

  {#if powerOffModalError}
    <div
      role="alert"
      class="flex items-start gap-2 rounded-xl border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-accent-rose"
    >
      <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
      <span>{powerOffModalError}</span>
    </div>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      disabled={powerOffSubmitting}
      onclick={() => handlePowerOffOpenChange(false)}
      class="studio-focus-ring studio-disabled-surface rounded-xl border border-studio-border bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.console.btControls.cancelButton}
    </button>
    <button
      type="button"
      disabled={!powerOffRiskChecked || powerOffSubmitting}
      onclick={() => void confirmClearBtAndPowerOff()}
      class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-xl border border-transparent bg-[#e11d48] px-3.5 py-1.5 text-xs font-semibold text-white transition-colors hover:bg-[#be123c]"
    >
      <PowerOff class="h-3.5 w-3.5" />
      <span>{m.console.btControls.confirmExecuteButton}</span>
    </button>
  {/snippet}
</AppModal>
