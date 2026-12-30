<script lang="ts">
import { Send } from '@lucide/svelte';
import { deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';
import { AppModal } from '../ui';
import MiniCurveSparkline from './MiniCurveSparkline.svelte';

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

let m = $derived(i18nStore.m);
let suggestedTags = $derived(deviceStore.communityTags.slice(0, 6));

async function handleSubmit(): Promise<void> {
  if (submitting || !title.trim()) return;
  if (!deviceStore.communitySession.signedIn) {
    onOpenChange(false);
    onRequireSignIn?.();
    return;
  }
  submitting = true;
  try {
    const hardwarePayload = eqWorkbenchStore.buildHardwarePayload();
    const published = await deviceStore.publishCurrentPeqToCommunity(
      {
        title: title.trim(),
        summary: summary.trim(),
        tag: tag.trim(),
        region: deviceStore.communitySession.region,
      },
      {
        bands: hardwarePayload.bands,
        preGainDb: hardwarePayload.preGainDb,
      },
    );
    if (published) {
      title = '';
      tag = '';
      summary = '';
      onOpenChange(false);
    }
  } finally {
    submitting = false;
  }
}
</script>

<AppModal
  {open}
  {onOpenChange}
  title={m.eq.community.modalTitlePublish}
  maxWidth="md"
>
  {#snippet icon()}
    <Send class="h-4 w-4 text-accent-cyan" />
  {/snippet}

  {#if !deviceStore.communitySession.signedIn}
    <div class="space-y-3 rounded-xl border border-studio-border-soft bg-studio-bg/80 p-4 text-center">
      <p class="text-xs text-studio-muted">{m.eq.community.publishSignInHint}</p>
      <button
        type="button"
        onclick={() => {
          onOpenChange(false);
          onRequireSignIn?.();
        }}
        class="inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-92"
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

      {#if eqWorkbenchStore.exceedsHardwareLimit}
        <p class="rounded-lg border border-accent-amber/40 bg-accent-amber/10 px-2.5 py-1.5 text-[11px] text-accent-amber">
          {m.eq.workbench.overflowHint(
            eqWorkbenchStore.bands.length,
            eqWorkbenchStore.hardwareBandLimit,
          )}
        </p>
      {/if}

      <div class="space-y-1">
        <input
          type="text"
          disabled={submitting}
          bind:value={title}
          placeholder={m.eq.community.publishTitlePlaceholder}
          class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
        />
      </div>

      <div class="space-y-1.5">
        <input
          type="text"
          disabled={submitting}
          bind:value={tag}
          placeholder={m.eq.community.publishTagPlaceholder}
          class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
        />
        {#if suggestedTags.length > 0}
          <div class="flex flex-wrap items-center gap-1">
            {#each suggestedTags as item (item.uuid)}
              <button
                type="button"
                onclick={() => (tag = item.title)}
                class={`rounded-md border px-2 py-0.5 text-[10.5px] transition-colors ${
                  tag === item.title
                    ? 'border-accent-cyan/60 bg-accent-cyan/14 text-accent-cyan'
                    : 'border-studio-border-soft bg-studio-surface text-studio-muted hover:text-studio-ink'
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
          class="studio-focus-ring studio-disabled-input w-full rounded-xl border border-studio-border bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan/60 focus:outline-none"
        ></textarea>
      </div>

      <div class="flex justify-end">
        <button
          type="submit"
          disabled={submitting || !title.trim()}
          class="studio-focus-ring studio-disabled-accent inline-flex items-center gap-1.5 rounded-xl border border-transparent bg-accent-cyan px-4 py-2 text-xs font-semibold text-studio-on-accent hover:opacity-92"
        >
          <Send class="h-3.5 w-3.5" />
          <span>{m.eq.community.publishSubmitButton}</span>
        </button>
      </div>
    </form>
  {/if}
</AppModal>
