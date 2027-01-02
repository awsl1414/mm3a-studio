<script lang="ts">
import { AlertCircle, AlertTriangle, Info, Loader2, Send } from '@lucide/svelte';
import { PEQ_LIMITS } from '../../lib/constants';
import { formatCommandError } from '../../lib/i18n';
import { deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';
import type { CommandError } from '../../lib/types';
import { AppModal } from '../ui';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

const FALLBACK_PUBLISH_ERROR: CommandError = {
  code: 'INTERNAL_ERROR',
  message: '',
  recoverable: true,
};

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRequireSignIn?: () => void;
}

let { open, onOpenChange, onRequireSignIn }: Props = $props();

let title = $state('');
let tag = $state('');
let summary = $state('');
let submitting = $state(false);
let publishError = $state<string | null>(null);

let m = $derived(i18nStore.m);
let suggestedTags = $derived(deviceStore.communityTags.slice(0, 6));
let communityPayload = $derived(eqWorkbenchStore.buildCommunityPayload());
let exceedsCommunityLimit = $derived(eqWorkbenchStore.exceedsCommunityLimit);
let hasOmittedInactiveSlots = $derived(
  !exceedsCommunityLimit && eqWorkbenchStore.bands.length > PEQ_LIMITS.BAND_COUNT,
);

$effect(() => {
  if (!open) {
    publishError = null;
  }
});

function closeModal(): void {
  publishError = null;
  onOpenChange(false);
}

function handleOpenChange(nextOpen: boolean): void {
  if (submitting && !nextOpen) return;
  if (!nextOpen) {
    closeModal();
    return;
  }
  publishError = null;
  onOpenChange(nextOpen);
}

async function handleSubmit(): Promise<void> {
  if (submitting || !title.trim() || exceedsCommunityLimit || !communityPayload.ok) return;
  if (!deviceStore.communitySession.signedIn) {
    closeModal();
    onRequireSignIn?.();
    return;
  }
  submitting = true;
  publishError = null;
  let published = false;
  try {
    published =
      (await deviceStore.publishCurrentPeqToCommunity(
        {
          title: title.trim(),
          summary: summary.trim(),
          tag: tag.trim(),
          region: deviceStore.communitySession.region,
        },
        {
          bands: communityPayload.bands,
          preGainDb: communityPayload.preGainDb,
        },
      )) !== null;
    if (!published) {
      publishError = formatCommandError(
        deviceStore.lastError ?? FALLBACK_PUBLISH_ERROR,
        m,
        i18nStore.locale,
      );
    }
  } finally {
    submitting = false;
  }
  if (published) {
    title = '';
    tag = '';
    summary = '';
    closeModal();
  }
}
</script>

<AppModal
  {open}
  onOpenChange={handleOpenChange}
  title={m.eq.community.modalTitlePublish}
  maxWidth="md"
  closeDisabled={submitting}
>
  {#snippet icon()}
    <Send class="h-4 w-4 text-accent-cyan" />
  {/snippet}

  {#if !deviceStore.communitySession.signedIn}
    <div class="space-y-3 rounded-[var(--studio-radius-inner)] border border-studio-border-soft bg-studio-bg/80 p-4 text-center">
      <p class="text-xs text-studio-muted">{m.eq.community.publishSignInHint}</p>
      <button
        type="button"
        onclick={() => {
          onOpenChange(false);
          onRequireSignIn?.();
        }}
        class="inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-92"
      >
        {m.eq.community.signInButton}
      </button>
    </div>
  {:else}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void handleSubmit();
      }}
      class="space-y-3"
    >
      <MiniCurveSparkline
        bands={eqWorkbenchStore.bands}
        preGainDb={eqWorkbenchStore.preGainDb}
        sampleRateHz={deviceStore.snapshot.stream.sampleRateHz}
        height={64}
        accent="cyan"
      />

      {#if exceedsCommunityLimit}
        <div
          role="alert"
          data-testid="community-publish-8band-limit-banner"
          class="flex items-start gap-2 rounded-[var(--studio-radius-control)] border border-accent-rose/45 bg-accent-rose/10 px-2.5 py-2 text-[11px] text-studio-ink"
        >
          <AlertTriangle class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-rose" />
          <span>
            {m.eq.community.publishBandLimitBlocked(
              eqWorkbenchStore.activeBandsCount,
              PEQ_LIMITS.BAND_COUNT,
            )}
          </span>
        </div>
      {:else if hasOmittedInactiveSlots}
        <div
          class="flex items-start gap-2 rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/8 px-2.5 py-1.5 text-[11px] text-studio-muted"
        >
          <Info class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" />
          <span>
            {m.eq.community.publishInactiveOmittedHint(
              eqWorkbenchStore.activeBandsCount,
              PEQ_LIMITS.BAND_COUNT,
            )}
          </span>
        </div>
      {/if}

      <div class="space-y-1">
        <input
          type="text"
          disabled={submitting}
          bind:value={title}
          placeholder={m.eq.community.publishTitlePlaceholder}
          class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
        />
      </div>

      <div class="space-y-1.5">
        <input
          type="text"
          disabled={submitting}
          bind:value={tag}
          placeholder={m.eq.community.publishTagPlaceholder}
          class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
        />
        {#if suggestedTags.length > 0}
          <div class="flex flex-wrap items-center gap-1">
            {#each suggestedTags as item (item.uuid)}
              <button
                type="button"
                disabled={submitting}
                onclick={() => (tag = item.title)}
                class={`studio-disabled-surface rounded-full border px-2.5 py-0.5 text-[10.5px] transition-colors ${
                  tag === item.title
                    ? 'border-accent-cyan/60 bg-accent-cyan/14 text-accent-cyan'
                    : 'border-[var(--studio-card-border-soft)] bg-studio-surface text-studio-muted hover:text-studio-ink'
                }`}
              >
                {item.title}
              </button>
            {/each}
          </div>
        {/if}
      </div>

      <div>
        <textarea
          rows="3"
          disabled={submitting}
          bind:value={summary}
          placeholder={m.eq.community.publishSummaryPlaceholder}
          class="studio-focus-ring studio-disabled-input w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
        ></textarea>
      </div>

      {#if publishError}
        <div
          data-testid="community-publish-modal-error"
          role="alert"
          class="flex items-start gap-2 rounded-[var(--studio-radius-control)] border border-accent-rose/55 bg-accent-rose/12 px-3 py-2 text-xs text-accent-rose"
        >
          <AlertCircle class="mt-0.5 h-4 w-4 shrink-0" />
          <span>{publishError}</span>
        </div>
      {/if}

      <div class="flex justify-end">
        <button
          type="submit"
          data-testid="community-publish-submit-btn"
          aria-busy={submitting}
          disabled={submitting || !title.trim() || exceedsCommunityLimit}
          class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-full border border-transparent bg-accent-cyan px-4 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-92"
        >
          {#if submitting}
            <Loader2 class="h-3.5 w-3.5 animate-spin" />
          {:else}
            <Send class="h-3.5 w-3.5" />
          {/if}
          <span>{m.eq.community.publishSubmitButton}</span>
        </button>
      </div>
    </form>
  {/if}
</AppModal>
