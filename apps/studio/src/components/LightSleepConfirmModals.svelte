<script lang="ts">
import { AlertCircle, ShieldAlert, Trash2 } from '@lucide/svelte';
import { formatCommandError } from '../lib/i18n';
import { deviceStore } from '../lib/stores';
import { useViewI18n } from '../lib/view-active-context';
import { AppModal } from './ui';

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
let prevMultipointOpen = false;

$effect(() => {
  const isOpen = showMultipointModal;
  if (isOpen && !prevMultipointOpen) {
    multipointAckRisk = false;
    multipointDisableLdac = false;
    multipointModalError = null;
  }
  prevMultipointOpen = isOpen;
});

function handleMultipointOpenChange(open: boolean): void {
  if (multipointSubmitting) return;
  onMultipointOpenChange(open);
  if (!open) {
    multipointAckRisk = false;
    multipointDisableLdac = false;
    multipointModalError = null;
  }
}

async function confirmEnableMultipointLabs(): Promise<void> {
  if (!multipointAckRisk || !multipointDisableLdac || multipointSubmitting) return;
  multipointSubmitting = true;
  multipointModalError = null;
  try {
    if (await deviceStore.setMultipointLabs(true, true, true)) handleMultipointOpenChange(false);
    else if (deviceStore.lastError)
      multipointModalError = formatCommandError(deviceStore.lastError, m, viewI18n.locale);
  } finally {
    multipointSubmitting = false;
  }
}

async function confirmClearBtPdl(): Promise<void> {
  if (clearPdlSubmitting) return;
  clearPdlSubmitting = true;
  try {
    if (await deviceStore.btClearPdl()) onClearPdlOpenChange(false);
  } finally {
    clearPdlSubmitting = false;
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
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      disabled={!multipointAckRisk || !multipointDisableLdac || multipointSubmitting}
      onclick={() => void confirmEnableMultipointLabs()}
      class="studio-btn-primary studio-focus-ring studio-disabled-accent rounded-full border border-transparent bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
    >
      {m.lightSleep.sleepAndLabs.multipointConfirmEnable}
    </button>
  {/snippet}
</AppModal>

<AppModal
  open={showClearPdlModal}
  onOpenChange={(next) => {
    if (!clearPdlSubmitting) onClearPdlOpenChange(next);
  }}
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

  {#snippet footer()}
    <button
      type="button"
      disabled={clearPdlSubmitting}
      onclick={() => onClearPdlOpenChange(false)}
      class="studio-btn-secondary studio-focus-ring studio-disabled-surface rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {m.lightSleep.sleepAndLabs.multipointCancel}
    </button>
    <button
      type="button"
      data-testid="device-bt-clear-pdl-confirm-btn"
      disabled={clearPdlSubmitting}
      onclick={() => void confirmClearBtPdl()}
      class="studio-btn-danger studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-[#e11d48] px-4 py-1.5 text-xs font-semibold text-white hover:bg-[#be123c]"
    >
      <Trash2 class="h-3.5 w-3.5" />
      <span>{m.lightSleep.sleepAndLabs.btClearPdlConfirmAction}</span>
    </button>
  {/snippet}
</AppModal>
