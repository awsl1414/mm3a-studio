<script lang="ts">
import {
  Bluetooth,
  BookOpen,
  CheckCircle2,
  Compass,
  Cpu,
  Keyboard,
  Loader2,
  PanelTop,
  Sliders,
  Smartphone,
  Sparkles,
  Usb,
  WifiOff,
} from '@lucide/svelte';
import type { OnboardingWelcomeStep } from '../../lib/onboarding/types';
import { deviceStore, i18nStore, onboardingStore, otaStore } from '../../lib/stores';
import { AppModal, LiquidGlassSegment } from '../ui';

const STEP_ITEMS: ReadonlyArray<{ id: '0' | '1' | '2' }> = [{ id: '0' }, { id: '1' }, { id: '2' }];
const STEP2_ROW_KEYS = ['tuning', 'volume', 'inputs', 'ledPower'] as const;
const DESKTOP_CARD_KEYS = ['tray', 'companion', 'automation', 'glossary'] as const;
const MOBILE_CARD_KEYS = ['dock', 'peq', 'firmware'] as const;

let copy = $derived(i18nStore.m.onboarding.welcome);
let isOtaLocked = $derived(otaStore.isOtaLocked || deviceStore.isOtaLocked);
let open = $derived(onboardingStore.welcomeOpen && !isOtaLocked);
let activeStep = $derived(onboardingStore.welcomeStep);
let activeStepId = $derived<'0' | '1' | '2'>(String(activeStep) as '0' | '1' | '2');

let platform = $derived(deviceStore.extendedPlatform);
let isMobileFormFactor = $derived(platform.formFactor === 'mobile');
let isLinux = $derived(platform.os === 'linux');
let isIos = $derived(platform.os === 'ios');
let isAndroid = $derived(platform.os === 'android');
let isOnline = $derived(deviceStore.isOnline);
let isConnecting = $derived(deviceStore.isConnecting);
let isPreviewMode = $derived(deviceStore.isPreviewMode);

function handleStepChange(next: '0' | '1' | '2'): void {
  onboardingStore.setWelcomeStep(Number(next) as OnboardingWelcomeStep);
}

function goPrev(): void {
  if (activeStep > 0) {
    onboardingStore.setWelcomeStep((activeStep - 1) as OnboardingWelcomeStep);
  }
}

function goNext(): void {
  if (activeStep < 2) {
    onboardingStore.setWelcomeStep((activeStep + 1) as OnboardingWelcomeStep);
  }
}

function handleFinish(): void {
  void onboardingStore.completeWelcome();
}

function handleExploreOfflineEq(): void {
  void onboardingStore.completeWelcome();
  if (!isOtaLocked) {
    deviceStore.navigateSection('eq_community');
  }
}
</script>

<AppModal
  {open}
  onOpenChange={(next) => onboardingStore.handleWelcomeOpenChange(next)}
  title={copy.modalTitle}
  subtitle={copy.modalSubtitle}
  maxWidth="lg"
  testId="onboarding-welcome-modal"
>
  {#snippet icon()}
    <div
      class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan"
    >
      <Compass class="h-4 w-4" aria-hidden="true" />
    </div>
  {/snippet}

  <div class="space-y-3.5">
    <div data-testid="welcome-step-tabs" class="w-full">
      <LiquidGlassSegment
        items={STEP_ITEMS}
        value={activeStepId}
        layout="equal"
        role="tablist"
        ariaLabel={copy.stepsAriaLabel}
        slotName="onboarding-welcome-steps"
        accent="cyan"
        class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        trackClass="gap-1 p-1"
        itemClass="flex min-h-10 items-center justify-center gap-1.5 rounded-full px-2.5 py-1.5 text-xs font-semibold sm:min-h-[36px]"
        onChange={handleStepChange}
      >
        {#snippet item({ item: entry, active })}
          <span
            class={`inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full font-mono text-[10px] font-bold ${
              active
                ? 'bg-accent-cyan/20 text-accent-cyan'
                : 'bg-studio-bg text-studio-subtle'
            }`}
          >
            {Number(entry.id) + 1}
          </span>
          <span class={`truncate ${active ? 'text-studio-ink' : 'text-studio-muted'}`}>
            {copy.stepLabels[Number(entry.id)]}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>

    {#if activeStep === 0}
      <div data-testid="welcome-step-1" class="space-y-3">
        {#if isMobileFormFactor}
          <div
            class="space-y-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 p-3.5"
          >
            <div class="flex items-center gap-2">
              <Bluetooth class="h-4 w-4 shrink-0 text-accent-cyan" aria-hidden="true" />
              <h3 class="text-xs font-bold text-studio-ink">{copy.step1.bleTitle}</h3>
            </div>
            <p class="text-xs leading-relaxed text-studio-muted">{copy.step1.bleDesc}</p>
            {#if isIos}
              <p
                data-testid="welcome-ios-note"
                class="rounded-[var(--studio-radius-control)] bg-studio-bg/80 px-2.5 py-2 text-[11.5px] leading-relaxed text-studio-muted"
              >
                {copy.step1.iosBleOnlyNote}
              </p>
            {:else if isAndroid}
              <p
                data-testid="welcome-android-note"
                class="rounded-[var(--studio-radius-control)] bg-studio-bg/80 px-2.5 py-2 text-[11.5px] leading-relaxed text-studio-muted"
              >
                {copy.step1.androidPendingNote}
              </p>
            {/if}
          </div>
        {:else}
          <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <div
              class="space-y-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 p-3.5"
            >
              <div class="flex items-center gap-2">
                <Usb class="h-4 w-4 shrink-0 text-accent-amber" aria-hidden="true" />
                <h3 class="text-xs font-bold text-studio-ink">{copy.step1.usbTitle}</h3>
              </div>
              <p class="text-xs leading-relaxed text-studio-muted">{copy.step1.usbDesc}</p>
              {#if isLinux}
                <p
                  data-testid="welcome-linux-note"
                  class="rounded-[var(--studio-radius-control)] bg-studio-bg/80 px-2.5 py-1.5 text-[11px] leading-relaxed text-studio-muted"
                >
                  {copy.step1.usbLinuxNote}
                </p>
              {/if}
            </div>

            <div
              class="space-y-2 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 p-3.5"
            >
              <div class="flex items-center gap-2">
                <Bluetooth class="h-4 w-4 shrink-0 text-accent-cyan" aria-hidden="true" />
                <h3 class="text-xs font-bold text-studio-ink">{copy.step1.bleTitle}</h3>
              </div>
              <p class="text-xs leading-relaxed text-studio-muted">{copy.step1.bleDesc}</p>
            </div>
          </div>

          <p
            class="rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border-soft)] bg-studio-bg/75 px-3 py-2 text-[11.5px] leading-relaxed text-studio-muted"
          >
            {copy.step1.bleKeepaliveNote}
          </p>
        {/if}

        <div
          data-testid="welcome-connection-status"
          class="flex items-center gap-2 rounded-full border border-[var(--studio-card-border-soft)] bg-studio-surface/75 px-3 py-2 text-[11.5px]"
        >
          {#if isOnline}
            <CheckCircle2 class="h-3.5 w-3.5 shrink-0 text-accent-emerald" aria-hidden="true" />
            <span class="min-w-0 flex-1 text-studio-ink">
              {copy.step1.connectedStatus(deviceStore.snapshot.deviceName)}
            </span>
          {:else if isConnecting}
            <Loader2 class="h-3.5 w-3.5 shrink-0 animate-spin text-accent-cyan" aria-hidden="true" />
            <span class="min-w-0 flex-1 text-studio-ink">{copy.step1.connectingStatus}</span>
          {:else}
            <WifiOff class="h-3.5 w-3.5 shrink-0 text-studio-subtle" aria-hidden="true" />
            <span class="min-w-0 flex-1 text-studio-muted">{copy.step1.offlineStatus}</span>
          {/if}
        </div>
      </div>
    {:else if activeStep === 1}
      <div data-testid="welcome-step-2" class="space-y-3">
        <p class="text-xs leading-relaxed text-studio-muted">{copy.step2.intro}</p>

        <div
          class="overflow-x-auto rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85"
        >
          <table class="w-full border-collapse text-left text-xs">
            <thead>
              <tr class="border-b border-[var(--studio-card-border-soft)] bg-studio-bg/70 text-[11px] font-semibold text-studio-muted">
                <th class="px-3 py-2">{copy.step2.colFeature}</th>
                <th class="px-3 py-2">{copy.step2.colStock}</th>
                <th class="px-3 py-2 text-accent-cyan">{copy.step2.colCustom}</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-[var(--studio-card-border-soft)]">
              {#each STEP2_ROW_KEYS as rowKey (rowKey)}
                <tr>
                  <td class="px-3 py-2 font-semibold text-studio-ink">
                    {copy.step2.rows[rowKey].feature}
                  </td>
                  <td class="px-3 py-2 text-studio-muted">{copy.step2.rows[rowKey].stock}</td>
                  <td class="px-3 py-2 text-studio-ink">{copy.step2.rows[rowKey].custom}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>

        <p
          class="rounded-[var(--studio-radius-control)] border border-accent-cyan/25 bg-accent-cyan/8 px-3 py-2 text-[11.5px] leading-relaxed text-studio-muted"
        >
          {copy.step2.reassurance}
        </p>
      </div>
    {:else}
      <div data-testid="welcome-step-3" class="space-y-2.5">
        {#if isMobileFormFactor}
          <div data-testid="welcome-mobile-cards" class="grid grid-cols-1 gap-2.5">
            {#each MOBILE_CARD_KEYS as cardKey (cardKey)}
              <div
                class="flex items-start gap-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 p-3"
              >
                <span class="mt-0.5 shrink-0 text-accent-cyan">
                  {#if cardKey === 'dock'}
                    <Smartphone class="h-4 w-4" aria-hidden="true" />
                  {:else if cardKey === 'peq'}
                    <Sliders class="h-4 w-4" aria-hidden="true" />
                  {:else}
                    <Cpu class="h-4 w-4" aria-hidden="true" />
                  {/if}
                </span>
                <div class="min-w-0 space-y-0.5">
                  <h3 class="text-xs font-bold text-studio-ink">
                    {copy.step3.mobileCards[cardKey].title}
                  </h3>
                  <p class="text-[11.5px] leading-relaxed text-studio-muted">
                    {copy.step3.mobileCards[cardKey].desc}
                  </p>
                </div>
              </div>
            {/each}
          </div>
        {:else}
          <div data-testid="welcome-desktop-cards" class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {#each DESKTOP_CARD_KEYS as cardKey (cardKey)}
              <div
                class="flex items-start gap-2.5 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/85 p-3"
              >
                <span class="mt-0.5 shrink-0 text-accent-cyan">
                  {#if cardKey === 'tray'}
                    <PanelTop class="h-4 w-4" aria-hidden="true" />
                  {:else if cardKey === 'companion'}
                    <Sparkles class="h-4 w-4" aria-hidden="true" />
                  {:else if cardKey === 'automation'}
                    <Keyboard class="h-4 w-4" aria-hidden="true" />
                  {:else}
                    <BookOpen class="h-4 w-4" aria-hidden="true" />
                  {/if}
                </span>
                <div class="min-w-0 space-y-0.5">
                  <h3 class="text-xs font-bold text-studio-ink">
                    {copy.step3.desktopCards[cardKey].title}
                  </h3>
                  <p class="text-[11.5px] leading-relaxed text-studio-muted">
                    {copy.step3.desktopCards[cardKey].desc}
                  </p>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="flex w-full flex-wrap items-center justify-between gap-2">
      <button
        type="button"
        data-testid="welcome-skip-btn"
        onclick={() => void onboardingStore.dismissWelcome()}
        class="studio-focus-ring cursor-pointer rounded-full px-2 py-1 text-[11.5px] font-medium text-studio-muted transition-colors hover:text-studio-ink"
      >
        {copy.actions.skipForNow}
      </button>

      <div class="flex flex-wrap items-center gap-2">
        {#if activeStep > 0}
          <button
            type="button"
            data-testid="welcome-prev-btn"
            onclick={goPrev}
            class="studio-btn-secondary studio-focus-ring min-h-9 cursor-pointer rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
          >
            {copy.actions.prev}
          </button>
        {/if}

        {#if activeStep < 2}
          <button
            type="button"
            data-testid="welcome-next-btn"
            onclick={goNext}
            class="studio-btn-primary studio-focus-ring min-h-9 cursor-pointer rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
          >
            {copy.actions.next}
          </button>
        {:else}
          {#if !isOnline && !isPreviewMode}
            <button
              type="button"
              data-testid="welcome-explore-offline-btn"
              onclick={handleExploreOfflineEq}
              class="studio-btn-secondary studio-focus-ring min-h-9 cursor-pointer rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
            >
              {copy.actions.exploreOfflineEq}
            </button>
          {:else if isPreviewMode}
            <button
              type="button"
              data-testid="welcome-continue-preview-btn"
              onclick={handleFinish}
              class="studio-btn-secondary studio-focus-ring min-h-9 cursor-pointer rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
            >
              {copy.actions.continuePreview}
            </button>
          {/if}
          <button
            type="button"
            data-testid="welcome-finish-btn"
            onclick={handleFinish}
            class="studio-btn-primary studio-focus-ring min-h-9 cursor-pointer rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
          >
            {copy.actions.startUsing}
          </button>
        {/if}
      </div>
    </div>
  {/snippet}
</AppModal>
