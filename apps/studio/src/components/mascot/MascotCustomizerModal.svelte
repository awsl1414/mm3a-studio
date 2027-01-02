<script lang="ts">
import { Check, ImagePlus, RotateCcw, Sparkles } from '@lucide/svelte';
import {
  INPUT_SOURCE_MAP,
  MASCOT_LIMITS,
  MASCOT_PERSONA_IDS,
  MASCOT_SIZES,
} from '../../lib/constants';
import { handleAvatarFileInputEvent } from '../../lib/mascot-avatar';
import { deviceStore, i18nStore, mascotStore, themeStore } from '../../lib/stores';
import type { MascotExpression } from '../../lib/types';
import StudioSwitch from '../StudioSwitch.svelte';
import { AppModal, LiquidCardSelector, LiquidGlassSegment, SettingRow, StudioSlider } from '../ui';
import MascotCharacter from './MascotCharacter.svelte';

const PREVIEW_EXPRESSIONS: readonly MascotExpression[] = [
  'calm',
  'listening',
  'tuning',
  'muted',
  'night_owl',
  'happy_tap',
];
const PREVIEW_EXPRESSION_ITEMS = PREVIEW_EXPRESSIONS.map((expr) => ({ id: expr }));
const MASCOT_SIZE_ITEMS = MASCOT_SIZES.map((sz) => ({ id: sz }));

let fileInput: HTMLInputElement | null = null;
let previewExpression = $state<MascotExpression>('calm');
let activeLedHex = $derived(INPUT_SOURCE_MAP[deviceStore.snapshot.inputSource].ledColorHex);

let m = $derived(i18nStore.m);
let copy = $derived(m.easterEggs.mascot.customizer);
let personasCopy = $derived(m.easterEggs.mascot.personas);
let expressionsCopy = $derived(m.easterEggs.mascot.expressions);
let sizesCopy = $derived(m.easterEggs.mascot.sizes);

let activeDisplayName = $derived(mascotStore.name || personasCopy[mascotStore.persona].name);
let effectivePreviewExpression = $derived<MascotExpression>(
  mascotStore.tapActive ? 'happy_tap' : previewExpression,
);
let previewLine = $derived(
  mascotStore.customGreeting || expressionsCopy[effectivePreviewExpression].line,
);
let avatarErrorMessage = $derived(
  mascotStore.avatarErrorCode ? m.easterEggs.avatarErrors[mascotStore.avatarErrorCode] : null,
);
let opacityPercent = $derived(Math.round(mascotStore.floatingOpacity * 100));
let personaCards = $derived(
  MASCOT_PERSONA_IDS.map((pid) => ({
    id: pid,
    pid,
    copy: personasCopy[pid],
    activePersona: mascotStore.persona === pid,
    selected: mascotStore.persona === pid && !mascotStore.customAvatar,
  })),
);

function handleFileChange(event: Event): void {
  void handleAvatarFileInputEvent(
    event,
    (dataUrl) => {
      mascotStore.setCustomAvatar(dataUrl);
    },
    (code) => {
      mascotStore.setAvatarErrorCode(code);
    },
  );
}
</script>

<AppModal
  open={mascotStore.customizerOpen}
  onOpenChange={(open) => {
    if (!open) mascotStore.setAvatarErrorCode(null);
    mascotStore.setCustomizerOpen(open);
  }}
  title={copy.title}
  subtitle={copy.subtitle}
  maxWidth="lg"
>
  {#snippet icon()}
    <div class="flex h-9 w-9 items-center justify-center rounded-[var(--studio-radius-inner)] border border-accent-rose/40 bg-accent-rose/12 text-accent-rose">
      <Sparkles class="h-4 w-4" />
    </div>
  {/snippet}

  <div class="max-h-[65vh] space-y-4 overflow-x-hidden overflow-y-auto px-1 py-0.5">
    <!-- 实时所见即所得互动预览区 -->
    <div class="rounded-[var(--studio-radius-inner)] border border-studio-border bg-studio-bg/90 p-3.5">
      <div class="flex items-center justify-between gap-2">
        <span class="text-[11px] font-semibold text-studio-muted">{copy.previewHeading}</span>
        <span class="rounded-full bg-accent-rose/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-accent-rose">
          {expressionsCopy[effectivePreviewExpression].chip}
        </span>
      </div>

      <div class="mt-2.5 flex items-center gap-4">
        <button
          type="button"
          onclick={() => mascotStore.triggerTapReaction()}
          aria-label={m.easterEggs.mascot.slot.tapMascotAriaLabel}
          class="h-24 w-24 shrink-0 cursor-pointer rounded-[var(--studio-radius-inner)] border border-accent-rose/35 bg-studio-surface/90 p-1.5 transition-transform hover:scale-105 focus-visible:outline-2 focus-visible:outline-accent-cyan"
        >
          <MascotCharacter
            variant="portrait"
            persona={mascotStore.persona}
            expression={effectivePreviewExpression}
            theme={themeStore.theme}
            ledColorHex={activeLedHex}
            customAvatar={mascotStore.customAvatar}
            vuLevel={effectivePreviewExpression === 'listening' ? 0.78 : 0.25}
            audioReactive={mascotStore.audioReactive}
            tapped={mascotStore.tapActive}
            ariaLabel={activeDisplayName}
          />
        </button>

        <div class="min-w-0 flex-1 space-y-1.5">
          <div class="flex items-center gap-2">
            <span class="truncate text-sm font-bold text-studio-ink">{activeDisplayName}</span>
            <span class="rounded border border-studio-border bg-studio-surface px-1.5 py-0.5 text-[10px] font-medium text-studio-subtle">
              {sizesCopy[mascotStore.size].label}
            </span>
          </div>
          <p class="line-clamp-2 text-xs leading-relaxed text-studio-muted">{previewLine}</p>
          <p class="text-[10px] text-studio-subtle">{copy.previewTapHint}</p>
        </div>
      </div>

      <div class="mt-3 border-t border-studio-border-soft pt-2.5">
        <LiquidGlassSegment
          items={PREVIEW_EXPRESSION_ITEMS}
          value={previewExpression}
          layout="equal"
          role="radiogroup"
          ariaLabel={copy.previewHeading}
          slotName="mascot-customizer-expressions"
          accent="cyan"
          trackClass="rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
          itemClass="flex items-center justify-center whitespace-nowrap rounded-full px-2 py-1 text-center text-[10px] font-medium"
          onChange={(expr) => (previewExpression = expr)}
        >
          {#snippet item({ item: entry, active })}
            <span class={active ? 'text-studio-ink' : 'text-studio-muted'}>
              {expressionsCopy[entry.id].label}
            </span>
          {/snippet}
        </LiquidGlassSegment>
      </div>
    </div>

    <!-- 3 套内置原创角色可视化选择 -->
    <div class="space-y-2">
      <div class="text-xs font-semibold text-studio-ink">{copy.personaLabel}</div>
      <LiquidCardSelector
        items={personaCards}
        value={mascotStore.persona}
        accent="amber"
        columnsClass="grid-cols-1 sm:grid-cols-3"
        cardClass="items-center p-2.5 text-center"
        ariaLabel={copy.personaLabel}
        slotName="mascot-customizer-personas"
        onSelect={(_, card) => mascotStore.setPersona(card.pid)}
      >
        {#snippet renderItem(card)}
          <div class="relative h-16 w-16">
            <MascotCharacter
              variant="portrait"
              persona={card.pid}
              expression={card.activePersona ? effectivePreviewExpression : 'calm'}
              theme={themeStore.theme}
              ledColorHex={activeLedHex}
              vuLevel={0.3}
              audioReactive={false}
              ariaLabel={card.copy.name}
            />
            {#if card.selected}
              <span class="studio-check-pop absolute -top-1 -right-1 flex h-4 w-4 items-center justify-center rounded-full bg-accent-amber text-studio-on-accent shadow">
                <Check class="h-2.5 w-2.5" />
              </span>
            {/if}
          </div>
          <div class="mt-1.5 text-xs font-semibold text-studio-ink">{card.copy.name}</div>
          <div class="mt-0.5 space-y-0.5 text-[10px] leading-snug text-studio-muted">
            {#each card.copy.tagline.split(' · ') as part, partIdx (partIdx)}
              <div class="whitespace-nowrap">{part}</div>
            {/each}
          </div>
        {/snippet}
      </LiquidCardSelector>
    </div>

    <!-- 爱称与自定义台词 -->
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <label class="block space-y-1.5">
        <div class="flex items-center justify-between text-xs">
          <span class="font-medium text-studio-ink">{copy.nameLabel}</span>
          <span class="font-mono text-[10px] text-studio-subtle tabular-nums">
            {Array.from(mascotStore.name).length}/{MASCOT_LIMITS.NAME_MAX_LEN}
          </span>
        </div>
        <input
          type="text"
          maxlength={MASCOT_LIMITS.NAME_MAX_LEN}
          value={mascotStore.name}
          oninput={(e) => mascotStore.setName((e.currentTarget as HTMLInputElement).value)}
          placeholder={copy.namePlaceholder}
          class="w-full rounded-[var(--studio-radius-control)] border border-studio-border bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan focus:outline-none"
        />
      </label>

      <label class="block space-y-1.5">
        <div class="flex items-center justify-between text-xs">
          <span class="font-medium text-studio-ink">{copy.customGreetingLabel}</span>
          <span class="font-mono text-[10px] text-studio-subtle tabular-nums">
            {Array.from(mascotStore.customGreeting).length}/{MASCOT_LIMITS.CUSTOM_GREETING_MAX_LEN}
          </span>
        </div>
        <input
          type="text"
          maxlength={MASCOT_LIMITS.CUSTOM_GREETING_MAX_LEN}
          value={mascotStore.customGreeting}
          oninput={(e) => mascotStore.setCustomGreeting((e.currentTarget as HTMLInputElement).value)}
          placeholder={copy.customGreetingPlaceholder}
          class="w-full rounded-[var(--studio-radius-control)] border border-studio-border bg-studio-bg px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan focus:outline-none"
        />
      </label>
    </div>

    <!-- 本地自定义立绘上传 -->
    <div class="rounded-[var(--studio-radius-inner)] border border-studio-border-soft bg-studio-surface p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="min-w-0 flex-1">
          <div class="text-xs font-semibold text-studio-ink">{copy.customAvatarLabel}</div>
          <p class="mt-0.5 text-[11px] leading-snug text-studio-muted">{copy.customAvatarHint}</p>
        </div>
        <div class="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onclick={() => fileInput?.click()}
            class="inline-flex items-center gap-1.5 rounded-full border border-studio-border bg-studio-bg px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
          >
            <ImagePlus class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{copy.uploadButton}</span>
          </button>
          {#if mascotStore.customAvatar}
            <button
              type="button"
              onclick={() => mascotStore.setCustomAvatar(null)}
              class="inline-flex items-center gap-1 rounded-full border border-studio-border bg-studio-bg px-2.5 py-1.5 text-xs text-studio-muted hover:text-studio-ink"
            >
              <RotateCcw class="h-3.5 w-3.5" />
              <span>{copy.resetAvatarButton}</span>
            </button>
          {/if}
        </div>
      </div>

      <input
        bind:this={fileInput}
        type="file"
        accept="image/png,image/webp,image/svg+xml,image/jpeg"
        onchange={handleFileChange}
        class="hidden"
      />

      {#if avatarErrorMessage}
        <p class="mt-2 rounded-[var(--studio-radius-control)] border border-accent-rose/40 bg-accent-rose/10 px-2.5 py-1.5 text-[11px] text-accent-rose">
          {avatarErrorMessage}
        </p>
      {/if}
    </div>

    <!-- 尺寸档位选择 -->
    <div class="space-y-2">
      <div class="text-xs font-semibold text-studio-ink">{copy.sizeLabel}</div>
      <LiquidGlassSegment
        items={MASCOT_SIZE_ITEMS}
        value={mascotStore.size}
        role="radiogroup"
        ariaLabel={copy.sizeLabel}
        slotName="mascot-customizer-size"
        accent="cyan"
        trackClass="gap-1.5 rounded-full p-1 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        itemClass="flex flex-col items-center justify-center rounded-full px-3.5 py-2 text-center"
        onChange={(sz) => mascotStore.setSize(sz)}
      >
        {#snippet item({ item: entry, active })}
          <span class={`text-xs font-semibold ${active ? 'text-studio-ink' : 'text-studio-muted'}`}>
            {sizesCopy[entry.id].label}
          </span>
          <span class="mt-0.5 font-mono text-[10px] text-studio-subtle">
            {sizesCopy[entry.id].detail}
          </span>
        {/snippet}
      </LiquidGlassSegment>
    </div>

    <!-- 互动与桌面伴侣开关 -->
    <div class="space-y-2">
      <div class="text-xs font-semibold text-studio-ink">{copy.behaviorLabel}</div>

      <SettingRow title={copy.audioReactiveTitle} description={copy.audioReactiveDesc}>
        {#snippet control()}
          <StudioSwitch
            checked={mascotStore.audioReactive}
            label={copy.audioReactiveTitle}
            onChange={(checked) => mascotStore.setAudioReactive(checked)}
          />
        {/snippet}
      </SettingRow>

      <SettingRow title={copy.interactiveBubbleTitle} description={copy.interactiveBubbleDesc}>
        {#snippet control()}
          <StudioSwitch
            checked={mascotStore.interactiveBubble}
            label={copy.interactiveBubbleTitle}
            onChange={(checked) => mascotStore.setInteractiveBubble(checked)}
          />
        {/snippet}
      </SettingRow>

      {#if !deviceStore.platform.isMobile && mascotStore.desktopState.supported}
        <SettingRow title={copy.floatingCompanionTitle} description={copy.floatingCompanionDesc}>
          {#snippet control()}
            <StudioSwitch
              checked={mascotStore.desktopPetOpen}
              disabled={themeStore.pureMonitorMode}
              label={copy.floatingCompanionTitle}
              onChange={(checked) => {
                if (checked) {
                  void mascotStore.releaseToDesktop('user_summon');
                } else {
                  void mascotStore.recallToSidebar('user_recall');
                }
              }}
            />
          {/snippet}
        </SettingRow>

        {#if mascotStore.desktopPetOpen}
          <div class="rounded-[var(--studio-radius-inner)] border border-studio-border-soft bg-studio-surface px-3.5 py-2.5">
            <div class="flex items-center justify-between text-xs">
              <span class="font-medium text-studio-ink">{copy.floatingOpacityLabel}</span>
              <span class="font-mono text-xs text-accent-cyan tabular-nums">{opacityPercent}%</span>
            </div>
            <StudioSlider
              min={MASCOT_LIMITS.FLOATING_OPACITY_MIN}
              max={MASCOT_LIMITS.FLOATING_OPACITY_MAX}
              step={0.01}
              value={mascotStore.floatingOpacity}
              ariaLabel={copy.floatingOpacityLabel}
              accentColor="var(--color-accent-cyan)"
              class="mt-1.5"
              oninput={(val) => mascotStore.setFloatingOpacity(val)}
            />
          </div>
        {/if}
      {/if}

      <SettingRow title={copy.pureMonitorTitle} description={copy.pureMonitorDesc}>
        {#snippet control()}
          <StudioSwitch
            checked={themeStore.pureMonitorMode}
            label={copy.pureMonitorTitle}
            onChange={(checked) => themeStore.setPureMonitorMode(checked)}
          />
        {/snippet}
      </SettingRow>
    </div>
  </div>

  {#snippet footer()}
    <button
      type="button"
      onclick={() => mascotStore.resetDefaults()}
      class="inline-flex items-center gap-1.5 rounded-full border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      <RotateCcw class="h-3.5 w-3.5" />
      <span>{copy.resetDefaultsButton}</span>
    </button>

    <button
      type="button"
      onclick={() => mascotStore.closeCustomizer()}
      class="rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
    >
      {copy.doneButton}
    </button>
  {/snippet}
</AppModal>
