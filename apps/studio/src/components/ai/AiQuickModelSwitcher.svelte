<script lang="ts">
import { Bot, Check, ChevronDown, Cpu, Settings2, Sparkles } from '@lucide/svelte';
import { deviceStore } from '../../lib/stores';
import type { AiStore } from '../../lib/stores/ai.svelte';
import type { AiProviderKind } from '../../lib/types';
import { useViewI18n } from '../../lib/view-active-context';

interface Props {
  store: AiStore;
  onOpenSettings?: () => void;
}

let { store, onOpenSettings }: Props = $props();

let open = $state(false);
let rootEl = $state<HTMLDivElement | null>(null);

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m.ai.peqAssistant);
let protocols = $derived(viewI18n.m.ai.protocols);
let isMobileFormFactor = $derived(deviceStore.extendedPlatform.formFactor === 'mobile');

let effectiveProfile = $derived(store.effectiveProfileFor('peq_assistant'));
let pinnedProfileId = $derived(store.status.featureBindings.peqAssistantProfileId ?? null);
let pinnedProfile = $derived(
  pinnedProfileId ? (store.status.profiles.find((p) => p.id === pinnedProfileId) ?? null) : null,
);

let currentProtocolKind = $derived<AiProviderKind>(
  effectiveProfile ? effectiveProfile.providerKind : 'offline_rule',
);
let currentDisplayLabel = $derived(
  effectiveProfile
    ? `${effectiveProfile.name} · ${effectiveProfile.model}`
    : m.switcherOfflineLabel,
);

function handleWindowClick(event: MouseEvent): void {
  if (!open || !rootEl) return;
  const target = event.target;
  if (target instanceof Node && !rootEl.contains(target)) {
    open = false;
  }
}

function handleWindowKeydown(event: KeyboardEvent): void {
  if (open && event.key === 'Escape') {
    open = false;
  }
}

async function selectOffline(): Promise<void> {
  if (store.saving) return;
  await store.activateProfile(null, null);
  open = false;
}

async function selectProfileModel(profileId: string, model: string): Promise<void> {
  if (store.saving) return;
  await store.activateProfile(profileId, model);
  open = false;
}

function handleManageClick(): void {
  open = false;
  onOpenSettings?.();
}
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleWindowKeydown} />

<div bind:this={rootEl} class="relative inline-block">
  <button
    type="button"
    aria-haspopup="menu"
    aria-expanded={open}
    aria-label={m.switcherAriaLabel}
    disabled={store.saving}
    onclick={() => {
      open = !open;
    }}
    class="studio-btn-glass studio-focus-ring studio-disabled-surface inline-flex max-w-[260px] items-center gap-1.5 rounded-full border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] font-medium text-studio-ink hover:border-accent-cyan/60"
  >
    {#if currentProtocolKind === 'offline_rule'}
      <Cpu class="h-3.5 w-3.5 shrink-0 text-accent-amber" />
    {:else}
      <Bot class="h-3.5 w-3.5 shrink-0 text-accent-cyan" />
    {/if}
    <span class="truncate">{currentDisplayLabel}</span>
    <span
      class={`hidden shrink-0 rounded-full px-1.5 py-0.5 text-[9px] sm:inline ${
        currentProtocolKind === 'offline_rule'
          ? 'bg-accent-amber/12 text-accent-amber'
          : 'bg-accent-cyan/12 text-accent-cyan'
      }`}
    >
      {protocols[currentProtocolKind]}
    </span>
    <ChevronDown class="h-3 w-3 shrink-0 text-studio-muted" />
  </button>

  {#if open}
    {#if isMobileFormFactor}
      <button
        type="button"
        aria-label={viewI18n.m.common.actions.closeDialogAriaLabel}
        onclick={() => (open = false)}
        class="fixed inset-0 z-[55] bg-black/40 backdrop-blur-[2px]"
      ></button>
    {/if}
    <div
      role="menu"
      data-testid="ai-quick-model-switcher-menu"
      class={isMobileFormFactor
        ? 'studio-surface-glass studio-glass-floating fixed inset-x-4 bottom-[max(1rem,env(safe-area-inset-bottom))] z-[60] mx-auto max-w-[calc(100vw-2rem)] space-y-2 rounded-[var(--studio-radius-card)] border border-studio-border bg-studio-panel p-3 text-studio-ink shadow-2xl'
        : 'studio-surface-glass studio-glass-floating absolute right-0 z-30 mt-2 w-72 max-w-[calc(100vw-2rem)] space-y-2 rounded-[var(--studio-radius-card)] border border-studio-border bg-studio-panel p-2.5 text-studio-ink shadow-xl sm:w-80'}
    >
      {#if pinnedProfile}
        <div
          class="rounded-[var(--studio-radius-inner)] border border-accent-cyan/35 bg-accent-cyan/10 px-2.5 py-1.5 text-[11px] text-accent-cyan"
        >
          {m.switcherPinnedHint(pinnedProfile.name)}
        </div>
      {/if}

      <button
        type="button"
        role="menuitem"
        disabled={store.saving}
        onclick={() => void selectOffline()}
        class={`studio-disabled-surface flex w-full items-start justify-between gap-2 rounded-[var(--studio-radius-inner)] border px-2.5 py-2 text-left transition-colors ${
          !store.isRemoteActive
            ? 'border-accent-amber/60 bg-accent-amber/12 text-studio-ink'
            : 'border-studio-border-soft bg-studio-surface text-studio-muted hover:border-studio-border hover:text-studio-ink'
        }`}
      >
        <span class="min-w-0">
          <span class="flex items-center gap-1.5 text-xs font-semibold text-studio-ink">
            <Cpu class="h-3.5 w-3.5 text-accent-amber" />
            {m.switcherOfflineOptionTitle}
          </span>
          <span class="mt-0.5 block text-[10px] leading-snug text-studio-muted">
            {m.switcherOfflineOptionDesc}
          </span>
        </span>
        {#if !store.isRemoteActive}
          <Check class="mt-0.5 h-3.5 w-3.5 shrink-0 text-accent-amber" />
        {/if}
      </button>

      <div class="space-y-1.5 border-t border-studio-border-soft pt-2">
        <p class="px-1 text-[10px] font-medium text-studio-muted">{m.switcherProfilesHeading}</p>

        {#if store.status.profiles.length === 0}
          <p class="px-1 text-[11px] leading-relaxed text-studio-muted">
            {m.switcherNoProfilesHint}
          </p>
        {:else}
          <div class="max-h-56 space-y-1.5 overflow-x-hidden overflow-y-auto pr-0.5">
            {#each store.status.profiles as profile (profile.id)}
              <div
                class={`rounded-[var(--studio-radius-inner)] border p-2 ${
                  store.isRemoteActive && store.status.activeProfileId === profile.id
                    ? 'border-accent-cyan/60 bg-accent-cyan/10'
                    : 'border-studio-border-soft bg-studio-surface'
                }`}
              >
                <div class="flex items-center justify-between gap-2">
                  <button
                    type="button"
                    role="menuitem"
                    disabled={store.saving}
                    onclick={() => void selectProfileModel(profile.id, profile.model)}
                    class="flex min-w-0 flex-1 items-center gap-1.5 text-left disabled:cursor-not-allowed disabled:text-studio-disabled"
                  >
                    <Sparkles class="h-3 w-3 shrink-0 text-accent-cyan" />
                    <span class="truncate text-xs font-semibold text-studio-ink">
                      {profile.name}
                    </span>
                  </button>
                  <span
                    class="shrink-0 rounded-full bg-studio-elevated px-1.5 py-0.5 text-[9px] text-studio-muted"
                  >
                    {protocols[profile.providerKind]}
                  </span>
                </div>

                {#if profile.availableModels.length > 0}
                  <div class="mt-1.5 flex flex-wrap gap-1">
                    {#each profile.availableModels as candidateModel (candidateModel)}
                      <button
                        type="button"
                        role="menuitem"
                        disabled={store.saving}
                        onclick={() => void selectProfileModel(profile.id, candidateModel)}
                        class={`studio-disabled-surface rounded-full border px-2 py-0.5 font-mono text-[10px] transition-colors ${
                          store.isRemoteActive &&
                          store.status.activeProfileId === profile.id &&
                          profile.model === candidateModel
                            ? 'border-accent-cyan bg-accent-cyan/20 font-semibold text-studio-ink'
                            : 'border-studio-border-soft bg-studio-elevated text-studio-muted hover:border-accent-cyan/50 hover:text-studio-ink'
                        }`}
                      >
                        {candidateModel}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      </div>

      {#if onOpenSettings}
        <div class="border-t border-studio-border-soft pt-2">
          <button
            type="button"
            role="menuitem"
            onclick={handleManageClick}
            class="studio-focus-ring flex w-full items-center justify-center gap-1.5 rounded-[var(--studio-radius-control)] border border-studio-border bg-studio-surface px-2.5 py-1.5 text-xs font-medium text-studio-ink transition-colors hover:border-accent-cyan/60"
          >
            <Settings2 class="h-3.5 w-3.5 text-accent-cyan" />
            {m.switcherManageButton}
          </button>
        </div>
      {/if}
    </div>
  {/if}
</div>
