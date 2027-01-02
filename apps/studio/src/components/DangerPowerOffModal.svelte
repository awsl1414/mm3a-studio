<script lang="ts">
import { AlertCircle, PowerOff, ShieldAlert } from '@lucide/svelte';
import { formatCommandError } from '../lib/i18n';
import { deviceStore, i18nStore } from '../lib/stores';
import { AppModal } from './ui';

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

let { open, onOpenChange }: Props = $props();

let riskChecked = $state(false);
let submitting = $state(false);
let modalError = $state<string | null>(null);

let m = $derived(i18nStore.m);
let canConfirmDanger = $derived(deviceStore.canTriggerDangerPowerOff && !deviceStore.isOtaLocked);

// 父组件以编程方式关闭弹窗时同步复位危险勾选态与错误提示，防止下次打开残留勾选状态。
$effect(() => {
  if (!open) {
    riskChecked = false;
    modalError = null;
  }
});

function handleOpenChange(nextOpen: boolean): void {
  if (submitting) return;
  if (!nextOpen) {
    riskChecked = false;
    modalError = null;
  }
  onOpenChange(nextOpen);
}

async function confirmClearBtAndPowerOff(): Promise<void> {
  if (!riskChecked || submitting || !canConfirmDanger) return;
  submitting = true;
  modalError = null;
  try {
    const ok = await deviceStore.clearBtPairAndPowerOff(true);
    if (ok) {
      riskChecked = false;
      onOpenChange(false);
    } else if (deviceStore.lastError) {
      modalError = formatCommandError(deviceStore.lastError, m, i18nStore.locale);
    }
  } finally {
    submitting = false;
  }
}
</script>

<AppModal
  {open}
  onOpenChange={handleOpenChange}
  title={m.lightSleep.sleepAndLabs.btResetModalTitle}
  subtitle={m.lightSleep.sleepAndLabs.btResetModalBody}
  tone="danger"
  closeDisabled={submitting}
>
  {#snippet icon()}
    <ShieldAlert class="h-5 w-5 text-accent-rose" />
  {/snippet}

  <label class="flex cursor-pointer items-start gap-2.5 rounded-[var(--studio-radius-inner)] border border-accent-rose/35 bg-accent-rose/8 p-3 text-xs text-studio-ink">
    <input
      type="checkbox"
      disabled={submitting}
      checked={riskChecked}
      onchange={(e) => (riskChecked = (e.currentTarget as HTMLInputElement).checked)}
      class="mt-0.5 h-4 w-4 accent-[var(--color-accent-rose)]"
    />
    <span>{m.lightSleep.sleepAndLabs.btResetConfirmCheckbox}</span>
  </label>

  {#if modalError}
    <div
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
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface min-h-[44px] rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink sm:min-h-[32px]"
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      data-testid="danger-poweroff-confirm-btn"
      disabled={!riskChecked || submitting || !canConfirmDanger}
      onclick={() => void confirmClearBtAndPowerOff()}
      class="studio-btn-danger studio-focus-ring studio-disabled-accent inline-flex min-h-[44px] items-center justify-center gap-1.5 rounded-full border border-transparent bg-[#e11d48] px-4 py-1.5 text-xs font-semibold text-white hover:bg-[#be123c] sm:min-h-[32px]"
    >
      <PowerOff class="h-3.5 w-3.5" />
      <span>{m.lightSleep.sleepAndLabs.btResetConfirmExecute}</span>
    </button>
  {/snippet}
</AppModal>
