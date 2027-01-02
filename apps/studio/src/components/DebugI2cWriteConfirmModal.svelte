<script lang="ts">
import { AlertCircle, Loader2, ShieldAlert } from '@lucide/svelte';
import { formatCommandError } from '../lib/i18n';
import { debugStore, deviceStore } from '../lib/stores';
import type { CommandError } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import { AppModal, KeyValueRow } from './ui';

export interface PendingI2cWriteConfirm {
  bus: '0x58' | '0x5C';
  page: number;
  reg: number;
  value: number;
  pageHex: string;
  regHex: string;
  valueHex: string;
}

interface Props {
  pending: PendingI2cWriteConfirm | null;
  canWrite: boolean;
  onClose: () => void;
}

const FALLBACK_I2C_ERROR: CommandError = {
  code: 'INTERNAL_ERROR',
  message: '',
  recoverable: true,
};

let { pending, canWrite, onClose }: Props = $props();

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);

let submitting = $state(false);
let modalError = $state<string | null>(null);

// 切离 v2-debug、USB 断连或进入 OTA 锁定时立即关闭已打开的原始 I2C 写入确认弹窗，杜绝过时确认触发硬件写入。
$effect(() => {
  if (!pending) {
    modalError = null;
    return;
  }
  if (!canWrite && !submitting) {
    closeModal();
  }
});

function closeModal(): void {
  modalError = null;
  onClose();
}

function handleOpenChange(nextOpen: boolean): void {
  if (submitting && !nextOpen) return;
  if (!nextOpen) {
    closeModal();
  }
}

async function confirmWriteI2c(): Promise<void> {
  const req = pending;
  if (!req || submitting) return;
  if (!canWrite || deviceStore.isOtaLocked) {
    closeModal();
    return;
  }
  submitting = true;
  modalError = null;
  let succeeded = false;
  try {
    succeeded =
      (await debugStore.writeAcmI2cRegister(req.bus, req.page, req.reg, req.value)) !== null;
    if (!succeeded) {
      modalError = formatCommandError(
        deviceStore.lastError ?? FALLBACK_I2C_ERROR,
        m,
        viewI18n.locale,
      );
    }
  } finally {
    submitting = false;
  }
  if (succeeded) {
    closeModal();
  }
}
</script>

<AppModal
  open={pending !== null}
  onOpenChange={handleOpenChange}
  title={m.debug.ampBus.writeConfirmTitle}
  subtitle={m.debug.ampBus.writeConfirmSubtitle}
  tone="danger"
  closeDisabled={submitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-amber" />
  {/snippet}

  {#if pending}
    <div class="space-y-1.5 rounded-[var(--studio-radius-inner)] border border-accent-amber/40 bg-accent-amber/8 p-3 font-mono text-xs text-studio-ink">
      <KeyValueRow label={m.debug.ampBus.busLabel} value={pending.bus} tone="cyan" />
      <KeyValueRow label={m.debug.ampBus.columns.page} value={pending.pageHex} />
      <KeyValueRow label={m.debug.ampBus.columns.register} value={pending.regHex} tone="amber" />
      <KeyValueRow label={m.debug.ampBus.columns.value} value={pending.valueHex} />
    </div>
  {/if}

  {#if modalError}
    <div
      data-testid="debug-i2c-write-modal-error"
      role="alert"
      class="flex items-start gap-2 rounded-[var(--studio-radius-inner)] border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-accent-rose"
    >
      <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
      <span>{modalError}</span>
    </div>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      disabled={submitting}
      onclick={() => handleOpenChange(false)}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      data-testid="debug-i2c-write-confirm-btn"
      aria-busy={submitting}
      disabled={submitting || !canWrite}
      onclick={() => void confirmWriteI2c()}
      class="studio-btn-primary studio-focus-ring studio-disabled-accent inline-flex items-center justify-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
    >
      {#if submitting}
        <Loader2 class="h-3.5 w-3.5 animate-spin" />
      {/if}
      <span>{m.debug.ampBus.writeConfirmAction}</span>
    </button>
  {/snippet}
</AppModal>
