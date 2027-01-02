<script lang="ts">
import { AlertCircle, AlertTriangle, Loader2, ShieldAlert, Trash2 } from '@lucide/svelte';
import { isBtStandbyInUsbMode } from '../lib/bluetooth-feature-advisories';
import { formatCommandError } from '../lib/i18n';
import { deviceStore } from '../lib/stores';
import type { CommandError } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import { AppModal } from './ui';

const FALLBACK_COMMAND_ERROR: CommandError = {
  code: 'INTERNAL_ERROR',
  message: '',
  recoverable: true,
};

interface Props {
  showMultipointModal: boolean;
  showClearPdlModal: boolean;
  onMultipointOpenChange: (open: boolean) => void;
  onClearPdlOpenChange: (open: boolean) => void;
}

let {
  showMultipointModal,
  showClearPdlModal,
  onMultipointOpenChange,
  onClearPdlOpenChange,
}: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let multipointAckRisk = $state(false);
let multipointDisableLdac = $state(false);
let multipointSubmitting = $state(false);
let multipointModalError = $state<string | null>(null);
let clearPdlSubmitting = $state(false);
let clearPdlModalError = $state<string | null>(null);
let prevMultipointOpen = false;
let prevClearPdlOpen = false;

let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');
let showGameModeComboWarning = $derived(deviceStore.snapshot.btGameMode);
let canConfirmBtAction = $derived(
  deviceStore.canUseBtAdvanced &&
    !isBtStandbyInUsbMode({
      connected: deviceStore.snapshot.connected,
      inputSource: deviceStore.snapshot.inputSource,
      isPureBle: deviceStore.isPureBleConnection,
      usbKeepaliveEnabled: deviceStore.usbKeepaliveEnabled,
    }),
);

$effect(() => {
  const isOpen = showMultipointModal;
  if (!isOpen || !prevMultipointOpen) {
    resetMultipointState();
  }
  prevMultipointOpen = isOpen;
});

// 设备侧快照已同步开启一拖二时，若确认弹窗仍处于空闲打开态则自动收起，防止过时弹窗滞留
$effect(() => {
  if (showMultipointModal && !multipointSubmitting && deviceStore.snapshot.multipointEnabled) {
    closeMultipointModal();
  }
});

$effect(() => {
  const isOpen = showClearPdlModal;
  if (!isOpen || !prevClearPdlOpen) {
    clearPdlModalError = null;
  }
  prevClearPdlOpen = isOpen;
});

function resetMultipointState(): void {
  multipointAckRisk = false;
  multipointDisableLdac = false;
  multipointModalError = null;
}

// 编程式关闭与用户手动关闭分离：命令成功后的关闭绝不受 submitting 锁拦截
function closeMultipointModal(): void {
  resetMultipointState();
  onMultipointOpenChange(false);
}

function closeClearPdlModal(): void {
  clearPdlModalError = null;
  onClearPdlOpenChange(false);
}

function handleMultipointOpenChange(open: boolean): void {
  if (multipointSubmitting) return;
  if (!open) {
    closeMultipointModal();
    return;
  }
  onMultipointOpenChange(open);
}

function handleClearPdlOpenChange(open: boolean): void {
  if (clearPdlSubmitting) return;
  if (!open) {
    closeClearPdlModal();
    return;
  }
  onClearPdlOpenChange(open);
}

async function confirmEnableMultipointLabs(): Promise<void> {
  if (!multipointAckRisk || !multipointDisableLdac || multipointSubmitting || !canConfirmBtAction)
    return;
  multipointSubmitting = true;
  multipointModalError = null;
  let succeeded = false;
  try {
    succeeded = await deviceStore.setMultipointLabs(true, true, true);
    if (!succeeded) {
      multipointModalError = formatCommandError(
        deviceStore.lastError ?? FALLBACK_COMMAND_ERROR,
        m,
        viewI18n.locale,
      );
    }
  } finally {
    multipointSubmitting = false;
  }
  if (succeeded) {
    closeMultipointModal();
  }
}

async function confirmClearBtPdl(): Promise<void> {
  if (clearPdlSubmitting || !canConfirmBtAction) return;
  clearPdlSubmitting = true;
  clearPdlModalError = null;
  let succeeded = false;
  try {
    succeeded = await deviceStore.btClearPdl();
    if (!succeeded) {
      clearPdlModalError = formatCommandError(
        deviceStore.lastError ?? FALLBACK_COMMAND_ERROR,
        m,
        viewI18n.locale,
      );
    }
  } finally {
    clearPdlSubmitting = false;
  }
  if (succeeded) {
    closeClearPdlModal();
  }
}
</script>

<AppModal
  open={showMultipointModal}
  onOpenChange={handleMultipointOpenChange}
  title={m.lightSleep.sleepAndLabs.multipointModalTitle}
  subtitle={m.lightSleep.sleepAndLabs.multipointModalBody}
  tone="default"
  closeDisabled={multipointSubmitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-amber" />
  {/snippet}

  {#if showGameModeComboWarning}
    <div
      data-testid="multipoint-low-latency-combo-warning"
      role="status"
      class="flex items-start gap-2 rounded-[var(--studio-radius-inner)] border border-accent-amber/40 bg-accent-amber/10 px-3 py-2 text-[11px] leading-relaxed"
    >
      <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber" aria-hidden="true" />
      <div class="min-w-0 space-y-0.5">
        <p class="font-medium text-studio-ink">
          {m.lightSleep.sleepAndLabs.multipointModalGameModeWarningTitle}
        </p>
        <p class="break-words text-studio-muted">
          {m.lightSleep.sleepAndLabs.multipointModalGameModeWarningBody}
        </p>
      </div>
    </div>
  {/if}

  <div class="space-y-2">
    <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3 text-xs text-studio-ink">
      <input
        type="checkbox"
        disabled={multipointSubmitting}
        checked={multipointAckRisk}
        onchange={(e) => (multipointAckRisk = (e.currentTarget as HTMLInputElement).checked)}
        class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
      />
      <span>{m.lightSleep.sleepAndLabs.multipointAckRiskLabel}</span>
    </label>

    <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3 text-xs text-studio-ink">
      <input
        type="checkbox"
        disabled={multipointSubmitting}
        checked={multipointDisableLdac}
        onchange={(e) =>
          (multipointDisableLdac = (e.currentTarget as HTMLInputElement).checked)}
        class="mt-0.5 h-4 w-4 accent-[var(--color-accent-amber)]"
      />
      <span>{m.lightSleep.sleepAndLabs.multipointDisableLdacLabel}</span>
    </label>
  </div>

  {#if multipointModalError}
    <div
      data-testid="multipoint-modal-error"
      role="alert"
      class="flex items-start gap-2 rounded-[var(--studio-radius-inner)] border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-accent-rose"
    >
      <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
      <span>{multipointModalError}</span>
    </div>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      disabled={multipointSubmitting}
      onclick={() => handleMultipointOpenChange(false)}
      class={`studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-muted hover:text-studio-ink ${
        isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
      }`}
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      data-testid="multipoint-confirm-enable-btn"
      aria-busy={multipointSubmitting}
      disabled={!multipointAckRisk || !multipointDisableLdac || multipointSubmitting || !canConfirmBtAction}
      onclick={() => void confirmEnableMultipointLabs()}
      class={`studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center justify-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 text-xs font-semibold text-studio-on-accent ${
        isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
      }`}
    >
      {#if multipointSubmitting}
        <Loader2 class="h-3.5 w-3.5 animate-spin" />
        <span>{m.lightSleep.sleepAndLabs.multipointEnabling}</span>
      {:else}
        <span>{m.lightSleep.sleepAndLabs.multipointConfirmEnable}</span>
      {/if}
    </button>
  {/snippet}
</AppModal>

<AppModal
  open={showClearPdlModal}
  onOpenChange={handleClearPdlOpenChange}
  title={m.lightSleep.sleepAndLabs.btClearPdlModalTitle}
  subtitle={m.lightSleep.sleepAndLabs.btClearPdlModalBody}
  tone="danger"
  closeDisabled={clearPdlSubmitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-rose" />
  {/snippet}

  <p class="rounded-[var(--studio-radius-inner)] border border-accent-rose/35 bg-accent-rose/8 px-3 py-2 text-xs leading-relaxed text-studio-ink">
    {m.lightSleep.sleepAndLabs.btClearPdlModalHint}
  </p>

  {#if clearPdlModalError}
    <div
      data-testid="bt-clear-pdl-modal-error"
      role="alert"
      class="flex items-start gap-2 rounded-[var(--studio-radius-inner)] border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-accent-rose"
    >
      <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
      <span>{clearPdlModalError}</span>
    </div>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      disabled={clearPdlSubmitting}
      onclick={() => handleClearPdlOpenChange(false)}
      class={`studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 text-xs font-medium text-studio-muted hover:text-studio-ink ${
        isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
      }`}
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      data-testid="device-bt-clear-pdl-confirm-btn"
      aria-busy={clearPdlSubmitting}
      disabled={clearPdlSubmitting || !canConfirmBtAction}
      onclick={() => void confirmClearBtPdl()}
      class={`studio-btn-danger studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-[#e11d48] px-4 text-xs font-semibold text-white hover:bg-[#be123c] ${
        isMobileFormFactor ? 'min-h-[44px] py-2' : 'py-1.5'
      }`}
    >
      {#if clearPdlSubmitting}
        <Loader2 class="h-3.5 w-3.5 animate-spin" />
        <span>{m.lightSleep.sleepAndLabs.btClearPdlClearing}</span>
      {:else}
        <Trash2 class="h-3.5 w-3.5" />
        <span>{m.lightSleep.sleepAndLabs.btClearPdlConfirmAction}</span>
      {/if}
    </button>
  {/snippet}
</AppModal>
