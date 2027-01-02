<script lang="ts">
import { AlertTriangle, Info } from '@lucide/svelte';
import type { BtFeatureAdvisory } from '../lib/bluetooth-feature-advisories';
import { useViewI18n } from '../lib/view-active-context';

interface Props {
  advisories: readonly BtFeatureAdvisory[];
  btStandbyInUsb?: boolean;
}

let { advisories, btStandbyInUsb = false }: Props = $props();

const viewI18n = useViewI18n();
let copy = $derived(viewI18n.m.lightSleep.sleepAndLabs.advisories);

function resolveCopy(item: BtFeatureAdvisory): { title: string; body: string } {
  switch (item.id) {
    case 'bt_game_mode_and_multipoint':
      return {
        title: copy.gameAndMultipointTitle,
        body: item.hasAutoSafetyBufferFloor
          ? copy.gameAndMultipointBodyV2Full
          : copy.gameAndMultipointBodyGeneric,
      };
    case 'bt_game_mode_and_ldac':
      return {
        title: copy.gameAndLdacTitle,
        body: copy.gameAndLdacBody,
      };
    case 'multipoint_and_usb_keepalive':
      return {
        title: copy.multipointAndUsbKeepaliveTitle,
        body: copy.multipointAndUsbKeepaliveBody,
      };
    case 'bt_game_mode_active':
      return {
        title: copy.gameActiveTitle,
        body: copy.gameActiveBody,
      };
    case 'multipoint_active':
      return {
        title: copy.multipointActiveTitle,
        body: copy.multipointActiveBody,
      };
  }
}

let resolvedAdvisories = $derived(
  advisories.map((item) => ({
    item,
    isWarning: item.severity === 'warning',
    content: resolveCopy(item),
  })),
);
</script>

{#if btStandbyInUsb || resolvedAdvisories.length > 0}
  <div class="space-y-2" data-testid="bt-advisory-stack">
    {#if btStandbyInUsb}
      <div
        data-testid="bt-standby-usb-notice"
        role="status"
        class="flex items-start gap-2 rounded-[var(--studio-radius-inner)] border border-accent-cyan/35 bg-accent-cyan/10 px-3 py-2 text-[11px] leading-relaxed"
      >
        <Info class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
        <div class="min-w-0 space-y-0.5">
          <p class="font-medium text-studio-ink">{copy.btStandbyInUsbTitle}</p>
          <span class="block break-words text-studio-muted">{copy.btStandbyInUsbBody}</span>
        </div>
      </div>
    {/if}

    {#each resolvedAdvisories as { item, isWarning, content } (item.id)}
      <div
        data-testid={item.testId}
        data-advisory-severity={item.severity}
        role="status"
        class={`flex items-start gap-2 rounded-[var(--studio-radius-inner)] border px-3 py-2 text-[11px] leading-relaxed ${
          isWarning
            ? 'border-accent-amber/40 bg-accent-amber/10'
            : 'border-accent-cyan/35 bg-accent-cyan/10'
        }`}
      >
        {#if isWarning}
          <AlertTriangle
            class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber"
            aria-hidden="true"
          />
        {:else}
          <Info class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-cyan" aria-hidden="true" />
        {/if}
        <div class="min-w-0 space-y-0.5">
          <p class="font-medium text-studio-ink">{content.title}</p>
          <span class="block break-words text-studio-muted">{content.body}</span>
        </div>
      </div>
    {/each}
  </div>
{/if}
