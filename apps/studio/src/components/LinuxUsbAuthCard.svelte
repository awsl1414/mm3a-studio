<script lang="ts">
import {
  Check,
  CheckCircle2,
  Copy,
  Loader2,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Usb,
} from '@lucide/svelte';
import { onMount } from 'svelte';
import { deviceStore, i18nStore } from '../lib/stores';
import { KeyValueRow, SectionCard, StatusBanner } from './ui';

interface Props {
  variant?: 'card' | 'inline';
  onRetry?: () => void;
}

let { variant = 'card', onRetry }: Props = $props();

const COPY_RESET_MS = 1_600;

let copied = $state(false);
let copyTimer: ReturnType<typeof setTimeout> | null = null;

onMount(() => {
  if (!deviceStore.linuxUsbPermission) {
    void deviceStore.refreshLinuxUsbPermission();
  }
  return () => {
    if (copyTimer) {
      clearTimeout(copyTimer);
      copyTimer = null;
    }
  };
});

let m = $derived(i18nStore.m);
let copy = $derived(m.settings.linuxUsb);
let status = $derived(deviceStore.linuxUsbPermission);

let badgeTone = $derived.by(() => {
  switch (status?.state) {
    case 'authorized':
      return 'border-accent-emerald/50 bg-accent-emerald/15 text-accent-emerald';
    case 'permission_denied':
      return 'border-accent-amber/60 bg-accent-amber/15 text-accent-amber';
    default:
      return 'border-accent-cyan/45 bg-accent-cyan/12 text-accent-cyan';
  }
});

let statusDesc = $derived.by(() => {
  if (!status || status.state === 'not_applicable') return copy.statusDesc.rule_missing;
  return copy.statusDesc[status.state];
});

let nodesSummary = $derived(
  status && status.hidrawNodes.length > 0 ? status.hidrawNodes.join(', ') : copy.detectedNodesNone,
);

async function copyManualCommand(): Promise<void> {
  if (!status?.manualCommand || typeof navigator === 'undefined' || !navigator.clipboard) return;
  try {
    await navigator.clipboard.writeText(status.manualCommand);
    copied = true;
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => {
      copied = false;
      copyTimer = null;
    }, COPY_RESET_MS);
  } catch (err) {
    deviceStore.reportError({
      code: 'INTERNAL_ERROR',
      message: err instanceof Error ? err.message : 'Clipboard write failed',
      recoverable: true,
    });
  }
}
</script>

{#if status?.supported}
  {#if variant === 'inline'}
    <StatusBanner
      variant={status.state === 'permission_denied' ? 'warning' : 'offline'}
      title={status.state === 'permission_denied'
        ? m.console.offlineGuide.linuxDeniedTitle
        : copy.title}
    >
      {#snippet icon()}
        <div
          class={`flex h-10 w-10 items-center justify-center rounded-[var(--studio-radius-control)] border ${
            status.state === 'permission_denied'
              ? 'border-accent-amber/50 bg-accent-amber/15 text-accent-amber'
              : 'border-accent-cyan/40 bg-accent-cyan/10 text-accent-cyan'
          }`}
        >
          {#if status.state === 'permission_denied'}
            <ShieldAlert class="h-5 w-5" />
          {:else}
            <Usb class="h-5 w-5" />
          {/if}
        </div>
      {/snippet}

      <p>
        {status.state === 'permission_denied'
          ? m.console.offlineGuide.linuxDeniedBody
          : statusDesc}
      </p>

      {#if status.hidrawNodes.length > 0}
        <div class="mt-2 overflow-x-auto rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-bg/65 px-2.5 py-1.5">
          <KeyValueRow label={copy.detectedNodesLabel} value={nodesSummary} tone="amber" />
        </div>
      {/if}

      {#snippet action()}
        {#if status.pkexecAvailable}
          <button
            type="button"
            disabled={deviceStore.linuxUsbAuthorizing}
            onclick={() => void deviceStore.installLinuxUdevRules()}
            class="studio-focus-ring studio-disabled-accent inline-flex items-center justify-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
          >
            {#if deviceStore.linuxUsbAuthorizing}
              <Loader2 class="h-3.5 w-3.5 animate-spin" />
              <span>{m.console.offlineGuide.authorizingButton}</span>
            {:else}
              <ShieldCheck class="h-3.5 w-3.5" />
              <span>{m.console.offlineGuide.authorizeUsbButton}</span>
            {/if}
          </button>
        {:else}
          <button
            type="button"
            onclick={() => void copyManualCommand()}
            class="inline-flex items-center justify-center gap-1.5 rounded-full bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
          >
            {#if copied}
              <Check class="h-3.5 w-3.5" />
              <span>{copy.copiedCommandButton}</span>
            {:else}
              <Copy class="h-3.5 w-3.5" />
              <span>{m.console.offlineGuide.copyCommandButton}</span>
            {/if}
          </button>
        {/if}

        {#if onRetry}
          <button
            type="button"
            onclick={onRetry}
            class="inline-flex items-center justify-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-2 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
          >
            <RefreshCw class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{m.console.offlineGuide.retryButton}</span>
          </button>
        {/if}
      {/snippet}
    </StatusBanner>
  {:else}
    <SectionCard title={copy.title}>
      {#snippet icon()}
        <div class="flex h-9 w-9 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
          <Usb class="h-4 w-4" />
        </div>
      {/snippet}

      {#snippet titleBadge()}
        <span class={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[10px] font-semibold ${badgeTone}`}>
          {#if status.state === 'authorized'}
            <CheckCircle2 class="h-3 w-3" />
          {:else if status.state === 'permission_denied'}
            <ShieldAlert class="h-3 w-3" />
          {:else}
            <ShieldCheck class="h-3 w-3" />
          {/if}
          <span>{copy.states[status.state]}</span>
        </span>
      {/snippet}

      {#snippet headerRight()}
        <button
          type="button"
          disabled={deviceStore.linuxUsbAuthorizing}
          onclick={() => void deviceStore.refreshLinuxUsbPermission()}
          class="studio-focus-ring studio-disabled-surface inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
        >
          <RefreshCw class="h-3.5 w-3.5" />
          <span>{copy.recheckButton}</span>
        </button>

        {#if status.pkexecAvailable}
          <button
            type="button"
            disabled={deviceStore.linuxUsbAuthorizing}
            onclick={() => void deviceStore.installLinuxUdevRules()}
            class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
          >
            {#if deviceStore.linuxUsbAuthorizing}
              <Loader2 class="h-3.5 w-3.5 animate-spin" />
              <span>{copy.authorizingButton}</span>
            {:else}
              <ShieldCheck class="h-3.5 w-3.5" />
              <span>
                {status.state === 'authorized' ? copy.reauthorizeButton : copy.authorizeButton}
              </span>
            {/if}
          </button>
        {/if}
      {/snippet}

      {#if status.state !== 'authorized'}
        <p class="rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 px-3 py-2 text-xs leading-relaxed text-studio-muted">
          {statusDesc}
        </p>
      {/if}

      <div class="space-y-2 overflow-x-auto rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface px-3.5 py-2.5">
        <KeyValueRow
          label={copy.rulePathLabel}
          value={status.rulePath ?? copy.rulePathUninstalled}
        />
        <KeyValueRow
          label={copy.detectedNodesLabel}
          value={nodesSummary}
          tone={status.hidrawNodes.length > 0 ? 'cyan' : 'muted'}
        />
      </div>

      {#if !status.pkexecAvailable || status.state !== 'authorized'}
        <div class="space-y-1.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-bg/80 p-3">
          <div class="flex items-center justify-between gap-2">
            <span class="text-[11px] font-medium text-studio-muted">
              {status.pkexecAvailable ? copy.manualCommandTitle : copy.pkexecUnavailableHint}
            </span>
            <button
              type="button"
              onclick={() => void copyManualCommand()}
              class="inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] font-medium text-studio-ink hover:bg-studio-elevated"
            >
              {#if copied}
                <Check class="h-3 w-3 text-accent-emerald" />
                <span class="text-accent-emerald">{copy.copiedCommandButton}</span>
              {:else}
                <Copy class="h-3 w-3" />
                <span>{copy.copyCommandButton}</span>
              {/if}
            </button>
          </div>
          <pre class="overflow-x-auto rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-surface px-2.5 py-2 font-mono text-[11px] leading-relaxed text-studio-ink">{status.manualCommand}</pre>
        </div>
      {/if}
    </SectionCard>
  {/if}
{/if}
