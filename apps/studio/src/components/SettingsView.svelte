<script module lang="ts">
export type SettingsTabId = 'appearance' | 'companion' | 'ai' | 'general';

// 记住本次会话内上次停留的设置分区，切离设置页再切回时无缝续接
let rememberedSettingsTab: SettingsTabId = 'appearance';
</script>

<script lang="ts">
import {
  AppWindow,
  Bot,
  Check,
  Copy,
  EyeOff,
  Globe,
  Languages,
  Minimize2,
  Monitor,
  Moon,
  Palette,
  Pencil,
  Pin,
  Plus,
  Power,
  RefreshCw,
  Settings,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Trash2,
  Upload,
} from '@lucide/svelte';
import { type Component } from 'svelte';
import { BUILTIN_THEME_PALETTES, COMMUNITY_REGIONS } from '../lib/constants';
import { desktopSettingsChunks } from '../lib/desktop-chunks.svelte';
import { SUPPORTED_LOCALES } from '../lib/i18n';
import { resolveSettingsCards } from '../lib/platform-registry';
import { deviceStore, mascotStore, otaStore, themeStore } from '../lib/stores';
import type { AppearanceMode, CustomThemeDefinition, StudioThemeId } from '../lib/types';
import { useViewI18n } from '../lib/view-active-context';
import AiSettingsCard from './AiSettingsCard.svelte';
import CustomThemeEditor from './CustomThemeEditor.svelte';
import DataBackupCard from './DataBackupCard.svelte';
import NotificationSettingsCard from './NotificationSettingsCard.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import AppUpdateCard from './settings/AppUpdateCard.svelte';
import GlassAndMotionCard from './settings/GlassAndMotionCard.svelte';
import GlossaryEntryCard from './settings/GlossaryEntryCard.svelte';
import OnboardingEntryCard from './settings/OnboardingEntryCard.svelte';
import { AppModal, LiquidCardSelector, LiquidGlassSegment, PageContainer, SectionCard, SettingRow } from './ui';

let activeTab = $state<SettingsTabId>(rememberedSettingsTab);
let editorOpen = $state(false);
let editingTheme = $state<CustomThemeDefinition | null>(null);
let importOpen = $state(false);
let importJsonText = $state('');
let importError = $state<string | null>(null);
let LazyLinuxUsbAuthCard = $state.raw<Component<{ variant?: 'inline' | 'card' }> | null>(null);
let LazyAmbientEffectsCard = $derived(desktopSettingsChunks.AmbientEffectsCard);
let LazyMascotCharacter = $derived(desktopSettingsChunks.MascotCharacter);
let resolvedPlatform = $derived(deviceStore.extendedPlatform);
let visibleSettingsCardIds = $derived(
  new Set(
    resolveSettingsCards({
      platform: resolvedPlatform,
      device: deviceStore.capabilities,
      connected: deviceStore.isOnline,
      mascotDesktopSupported: true,
      linuxUsbSupported: Boolean(deviceStore.linuxUsbPermission?.supported),
    }).map((card) => card.id),
  ),
);

let showCompanionTab = $derived(
  !__MM3A_MOBILE_BUILD__ &&
    resolvedPlatform.formFactor !== 'mobile' &&
    (visibleSettingsCardIds.has('ambient_effects') ||
      visibleSettingsCardIds.has('desktop_mascot')),
);

let settingsTabs = $derived<ReadonlyArray<{ id: SettingsTabId }>>(
  showCompanionTab
    ? [{ id: 'appearance' }, { id: 'companion' }, { id: 'ai' }, { id: 'general' }]
    : [{ id: 'appearance' }, { id: 'ai' }, { id: 'general' }],
);

$effect(() => {
  if (!showCompanionTab && activeTab === 'companion') {
    activeTab = 'appearance';
    rememberedSettingsTab = 'appearance';
  }
});

$effect(() => {
  if (__MM3A_MOBILE_BUILD__) return;
  if (
    showCompanionTab &&
    activeTab === 'companion' &&
    (!desktopSettingsChunks.AmbientEffectsCard || !desktopSettingsChunks.MascotCharacter)
  ) {
    void desktopSettingsChunks.preload().catch(() => {
      // 预加载失败时不阻断渲染，待下次进入重试。
    });
  }
  if (activeTab === 'general' && visibleSettingsCardIds.has('linux_usb_auth') && !LazyLinuxUsbAuthCard) {
    void import('./LinuxUsbAuthCard.svelte').then((mod) => {
      LazyLinuxUsbAuthCard = mod.default;
    });
  }
});

const viewI18n = useViewI18n();
let m = $derived(viewI18n.m);
let copy = $derived(m.settings);

const APPEARANCE_MODE_ITEMS: ReadonlyArray<{ id: AppearanceMode }> = [
  { id: 'light' },
  { id: 'dark' },
  { id: 'system' },
];

let visibleBuiltinIds = $derived<readonly StudioThemeId[]>(
  themeStore.overdriveUnlocked
    ? ['sakura-sky', 'starlight-monitor', 'vdsf-overdrive']
    : ['sakura-sky', 'starlight-monitor'],
);

let activeScheme = $derived(themeStore.resolvedScheme);

let builtinThemeCards = $derived(
  visibleBuiltinIds.map((id) => ({
    id,
    tokens: BUILTIN_THEME_PALETTES[id][activeScheme],
    itemCopy: m.common.theme.items[id],
    isActive: themeStore.activeThemeId === id,
  })),
);

let customThemeCards = $derived(
  themeStore.customThemes.map((custom) => ({
    custom,
    tokens: custom.variants[activeScheme],
    isActive: themeStore.activeThemeId === custom.id,
  })),
);

let languageCards = $derived(
  SUPPORTED_LOCALES.map((localeId) => ({
    id: localeId,
    localeId,
    opt: copy.language.options[localeId],
    selected: themeStore.locale === localeId,
  })),
);

let regionCards = $derived(
  COMMUNITY_REGIONS.map((region) => ({
    id: region,
    region,
    label: m.eq.community.regions[region],
    selected: themeStore.communityDefaultRegion === region,
  })),
);

let mascotCopy = $derived(m.easterEggs.mascot);
let mascotDisplayName = $derived(mascotStore.name || mascotCopy.personas[mascotStore.persona].name);
let mascotExpression = $derived(
  deviceStore.resolveMascotExpression({
    theme: themeStore.theme,
    otaPhase: otaStore.otaProgress.phase,
    vuLevel: 0.32,
    audioReactive: mascotStore.audioReactive,
    tapped: mascotStore.tapActive,
  }),
);
let resolvedSchemeLabel = $derived(
  themeStore.resolvedScheme === 'light'
    ? copy.themes.lightSchemeLabel
    : copy.themes.darkSchemeLabel,
);

function handleSelectTab(next: SettingsTabId): void {
  activeTab = next;
  rememberedSettingsTab = next;
}

function openThemeEditor(def: CustomThemeDefinition | null): void {
  editingTheme = def;
  importOpen = false;
  editorOpen = true;
}

function closeThemeEditor(): void {
  themeStore.clearCustomThemePreview();
  editorOpen = false;
  editingTheme = null;
}

async function handleExportTheme(id: string): Promise<void> {
  const jsonText = themeStore.exportCustomThemeJson(id);
  if (!jsonText) return;
  if (typeof navigator !== 'undefined' && navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(jsonText);
    } catch {
      // 剪贴板不可用时静默降级。
    }
  }
}

function handleImportTheme(): void {
  const res = themeStore.importCustomThemeJson(importJsonText);
  if (!res.ok) {
    const errs = copy.themes.editor.validationErrors;
    importError =
      res.errorCode === 'invalid_json'
        ? errs.invalid_json
        : res.errorCode === 'invalid_name'
          ? errs.invalid_name
          : res.errorCode === 'invalid_base_scheme'
            ? errs.invalid_base_scheme
            : errs.invalid_token(res.invalidField ?? 'color');
    return;
  }
  importError = null;
  importJsonText = '';
  importOpen = false;
}
</script>

<PageContainer>
  <!-- 顶部 4 分区（移动端 3 分区）设置子导航 -->
  <div data-testid="settings-subnav" class="w-full max-w-2xl">
    <LiquidGlassSegment
      items={settingsTabs}
      value={activeTab}
      layout="equal"
      role="tablist"
      ariaLabel={copy.tabs.ariaLabel}
      slotName="settings-category-tabs"
      accent="cyan"
      class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
      trackClass="gap-1 p-1"
      itemClass={`flex items-center justify-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-semibold ${resolvedPlatform.formFactor === 'mobile' ? 'min-h-[44px]' : 'min-h-[38px]'}`}
      onChange={handleSelectTab}
    >
      {#snippet item({ item: entry, active })}
        <span class={active ? 'text-accent-cyan' : 'text-studio-subtle'}>
          {#if entry.id === 'appearance'}
            <Palette class="h-3.5 w-3.5" />
          {:else if entry.id === 'companion'}
            <Sparkles class="h-3.5 w-3.5" />
          {:else if entry.id === 'ai'}
            <Bot class="h-3.5 w-3.5" />
          {:else}
            <Settings class="h-3.5 w-3.5" />
          {/if}
        </span>
        <span class={`truncate ${active ? 'text-studio-ink' : 'text-studio-muted'}`}>
          {copy.tabs[entry.id]}
        </span>
      {/snippet}
    </LiquidGlassSegment>
  </div>

  <!-- Tab 1: 外观与材质 -->
  {#if activeTab === 'appearance'}
    <div data-testid="settings-tab-appearance" class="space-y-4">
      <SectionCard headingLevel="h2" title={copy.themes.title} class="space-y-4">
        {#snippet icon()}
          <div class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-rose/35 bg-accent-rose/10 text-accent-rose">
            <Palette class="h-4 w-4" />
          </div>
        {/snippet}

        {#snippet headerRight()}
          <button
            type="button"
            onclick={() => {
              editorOpen = false;
              importError = null;
              importOpen = true;
            }}
            class={`studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${resolvedPlatform.formFactor === 'mobile' ? 'min-h-[40px]' : ''}`}
          >
            <Upload class="h-3.5 w-3.5 text-accent-cyan" />
            <span>{copy.themes.importJsonButton}</span>
          </button>

          <button
            type="button"
            data-testid="new-custom-theme-btn"
            onclick={() => openThemeEditor(null)}
            class={`studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent ${resolvedPlatform.formFactor === 'mobile' ? 'min-h-[40px]' : ''}`}
          >
            <Plus class="h-3.5 w-3.5" />
            <span>{copy.themes.newThemeButton}</span>
          </button>
        {/snippet}

        <div
          data-testid="appearance-mode-section"
          class="flex flex-col gap-3 rounded-[var(--studio-radius-inner)] border border-[var(--studio-card-border-soft)] bg-studio-surface/75 p-3.5 lg:flex-row lg:items-center lg:justify-between lg:gap-4"
        >
          <div class="min-w-0 space-y-1">
            <div class="flex flex-wrap items-center gap-2">
              <h3 class="text-xs font-semibold text-studio-ink">
                {copy.themes.appearanceTitle}
              </h3>
              <span
                data-testid="appearance-mode-status-badge"
                class={`shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-medium ${
                  themeStore.appearanceMode === 'system'
                    ? 'border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan'
                    : 'border-[var(--studio-card-border)] bg-studio-panel text-studio-muted'
                }`}
              >
                {themeStore.appearanceMode === 'system'
                  ? copy.themes.appearanceSystemBadge(resolvedSchemeLabel)
                  : copy.themes.appearanceManualBadge(resolvedSchemeLabel)}
              </span>
            </div>
            <p class="text-[11px] leading-relaxed text-studio-muted">
              {copy.themes.appearanceDesc}
            </p>
          </div>

          <div data-testid="appearance-mode-segment" class="w-full shrink-0 lg:w-[348px]">
            <LiquidGlassSegment
              items={APPEARANCE_MODE_ITEMS}
              value={themeStore.appearanceMode}
              layout="equal"
              role="radiogroup"
              ariaLabel={copy.themes.appearanceAriaLabel}
              slotName="settings-appearance-mode"
              accent={themeStore.appearanceMode === 'light' ? 'amber' : 'cyan'}
              class="w-full [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
              trackClass="gap-1 p-1"
              itemClass={`flex items-center justify-center gap-1.5 whitespace-nowrap rounded-full px-3 py-1.5 text-center text-xs font-semibold ${resolvedPlatform.formFactor === 'mobile' ? 'min-h-[44px]' : 'min-h-[38px]'}`}
              onChange={(next) => themeStore.setAppearanceMode(next)}
            >
              {#snippet item({ item: entry, active })}
                {#if entry.id === 'light'}
                  <Sun
                    class={`h-3.5 w-3.5 shrink-0 ${active ? 'text-accent-amber' : 'text-studio-subtle'}`}
                  />
                  <span class={active ? 'text-studio-ink' : 'text-studio-muted'}>
                    {copy.themes.appearanceOptions.light}
                  </span>
                {:else if entry.id === 'dark'}
                  <Moon
                    class={`h-3.5 w-3.5 shrink-0 ${active ? 'text-accent-cyan' : 'text-studio-subtle'}`}
                  />
                  <span class={active ? 'text-studio-ink' : 'text-studio-muted'}>
                    {copy.themes.appearanceOptions.dark}
                  </span>
                {:else}
                  <Monitor
                    class={`h-3.5 w-3.5 shrink-0 ${active ? 'text-accent-cyan' : 'text-studio-subtle'}`}
                  />
                  <span class={active ? 'text-studio-ink' : 'text-studio-muted'}>
                    {copy.themes.appearanceOptions.system}
                  </span>
                {/if}
              {/snippet}
            </LiquidGlassSegment>
          </div>
        </div>

        <div class="space-y-2">
          <h3 class="text-xs font-semibold text-studio-muted">{copy.themes.builtinHeading}</h3>
          <LiquidCardSelector
            items={builtinThemeCards}
            value={themeStore.activeThemeId}
            accent="amber"
            columnsClass={visibleBuiltinIds.length >= 3
              ? 'grid-cols-1 sm:grid-cols-3'
              : 'grid-cols-1 sm:grid-cols-2'}
            cardClass="items-start p-3.5 text-left"
            ariaLabel={copy.themes.builtinHeading}
            dataAttrName="data-theme-card-id"
            slotName="settings-builtin-themes"
            onSelect={(id) => themeStore.selectTheme(id)}
          >
            {#snippet renderItem(card, selected)}
              <div class="mb-2 flex w-full items-center justify-between gap-2">
                <div class="flex items-center gap-1.5">
                  <span
                    class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                    style={`background:${card.tokens.bg}`}
                  ></span>
                  <span
                    class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                    style={`background:${card.tokens.panel}`}
                  ></span>
                  <span
                    class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                    style={`background:${card.tokens.accentCyan}`}
                  ></span>
                  <span
                    class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                    style={`background:${card.tokens.accentRose}`}
                  ></span>
                  <span
                    class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                    style={`background:${card.tokens.accentAmber}`}
                  ></span>
                </div>

                {#if selected}
                  <span class="studio-check-pop inline-flex items-center gap-1 rounded-full bg-accent-amber/20 px-2 py-0.5 text-[10px] font-semibold text-accent-amber">
                    <Check class="h-3 w-3" />
                    <span>{copy.themes.activeBadge}</span>
                  </span>
                {:else}
                  <span class="text-[10px] text-studio-subtle">
                    {copy.themes.dualVariantBadge}
                  </span>
                {/if}
              </div>

              <div class="text-xs font-semibold text-studio-ink">{card.itemCopy.label}</div>
              <div class="mt-0.5 text-[11px] text-studio-muted">{card.itemCopy.subtitle}</div>
            {/snippet}
          </LiquidCardSelector>
        </div>

        <div class="space-y-2 border-t border-studio-border-soft pt-3">
          <h3 class="text-xs font-semibold text-studio-muted">{copy.themes.customHeading}</h3>

          {#if customThemeCards.length === 0}
            <p
              data-testid="empty-custom-theme-hint"
              class="rounded-[var(--studio-radius-inner)] border border-dashed border-studio-border bg-studio-surface/70 px-3.5 py-3 text-xs leading-relaxed text-studio-muted"
            >
              {copy.themes.emptyCustomHint}
            </p>
          {:else}
            <div
              data-liquid-segment-slot="settings-custom-themes"
              class="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3"
            >
              {#each customThemeCards as entry (entry.custom.id)}
                <div
                  class={`flex flex-col justify-between rounded-[var(--studio-radius-inner)] border p-3.5 transition-[background-color,border-color,box-shadow] duration-150 ${
                    entry.isActive
                      ? 'border-accent-amber/75 bg-accent-amber/10'
                      : 'border-transparent bg-studio-surface'
                  }`}
                >
                  <button
                    type="button"
                    onclick={() => themeStore.selectTheme(entry.custom.id)}
                    class="w-full text-left"
                  >
                    <div class="mb-2 flex items-center justify-between gap-2">
                      <div class="flex items-center gap-1.5">
                        <span
                          class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                          style={`background:${entry.tokens.bg}`}
                        ></span>
                        <span
                          class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                          style={`background:${entry.tokens.panel}`}
                        ></span>
                        <span
                          class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                          style={`background:${entry.tokens.accentCyan}`}
                        ></span>
                        <span
                          class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                          style={`background:${entry.tokens.accentRose}`}
                        ></span>
                        <span
                          class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                          style={`background:${entry.tokens.accentAmber}`}
                        ></span>
                      </div>

                      {#if entry.isActive}
                        <span class="inline-flex items-center gap-1 rounded-full bg-accent-amber/20 px-2 py-0.5 text-[10px] font-semibold text-accent-amber">
                          <Check class="h-3 w-3" />
                          <span>{copy.themes.activeBadge}</span>
                        </span>
                      {:else}
                        <span class="text-[10px] text-studio-subtle">
                          {copy.themes.dualVariantBadge}
                        </span>
                      {/if}
                    </div>

                    <div class="truncate text-xs font-semibold text-studio-ink">{entry.custom.name}</div>
                  </button>

                  <div class="mt-3 flex items-center justify-end gap-1.5 border-t border-studio-border-soft pt-2.5">
                    <button
                      type="button"
                      onclick={() => openThemeEditor(entry.custom)}
                      class="studio-mobile-hit-slop inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1 text-[11px] text-studio-muted hover:text-studio-ink"
                    >
                      <Pencil class="h-3 w-3" />
                      <span>{copy.themes.editButton}</span>
                    </button>
                    <button
                      type="button"
                      onclick={() => void handleExportTheme(entry.custom.id)}
                      class="studio-mobile-hit-slop inline-flex items-center gap-1 rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2.5 py-1 text-[11px] text-studio-muted hover:text-studio-ink"
                    >
                      <Copy class="h-3 w-3" />
                      <span>{copy.themes.exportButton}</span>
                    </button>
                    <button
                      type="button"
                      onclick={() => themeStore.deleteCustomTheme(entry.custom.id)}
                      class="studio-mobile-hit-slop inline-flex items-center gap-1 rounded-full border border-accent-rose/40 bg-accent-rose/10 px-2.5 py-1 text-[11px] text-accent-rose hover:bg-accent-rose/20"
                    >
                      <Trash2 class="h-3 w-3" />
                      <span>{copy.themes.deleteButton}</span>
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      </SectionCard>

      <GlassAndMotionCard />
    </div>

  <!-- Tab 2: 氛围与伙伴（仅桌面端） -->
  {:else if activeTab === 'companion' && showCompanionTab}
    <div data-testid="settings-tab-companion" class="space-y-4">
      {#if !__MM3A_MOBILE_BUILD__ && visibleSettingsCardIds.has('desktop_mascot')}
        <div data-settings-card="desktop_mascot" class="contents">
          <SectionCard headingLevel="h2" title={copy.assistant.title} class="space-y-3">
            {#snippet icon()}
              <div class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-rose/35 bg-accent-rose/10 text-accent-rose">
                <Sparkles class="h-4 w-4" />
              </div>
            {/snippet}

            {#snippet headerRight()}
              <button
                type="button"
                data-testid="open-mascot-studio-btn"
                onclick={() => mascotStore.openCustomizer()}
                class={`studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated ${resolvedPlatform.formFactor === 'mobile' ? 'min-h-[40px]' : ''}`}
              >
                <SlidersHorizontal class="h-3.5 w-3.5 text-accent-rose" />
                <span>{copy.assistant.openStudioButton}</span>
              </button>
            {/snippet}

            <div class="flex items-center gap-3 rounded-[var(--studio-radius-inner)] border-0 bg-studio-surface p-3">
              <button
                type="button"
                onclick={() => mascotStore.triggerTapReaction()}
                aria-label={mascotCopy.slot.tapMascotAriaLabel}
                class="h-14 w-14 shrink-0 cursor-pointer rounded-full transition-transform hover:scale-105 focus-visible:outline-2 focus-visible:outline-accent-cyan"
              >
                {#if LazyMascotCharacter}
                  <LazyMascotCharacter
                    persona={mascotStore.persona}
                    expression={mascotExpression}
                    customAvatar={mascotStore.customAvatar}
                    vuLevel={0.45}
                    audioReactive={mascotStore.audioReactive}
                    tapped={mascotStore.tapActive}
                    ariaLabel={mascotDisplayName}
                  />
                {/if}
              </button>
              <div class="min-w-0 flex-1 space-y-1">
                <div class="flex flex-wrap items-center gap-1.5">
                  <span class="truncate text-xs font-bold text-studio-ink">{mascotDisplayName}</span>
                  <span class="rounded-full bg-accent-rose/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-accent-rose">
                    {mascotCopy.expressions[mascotExpression].chip}
                  </span>
                  <span class="rounded-full border border-[var(--studio-card-border)] bg-studio-bg px-2 py-0.5 text-[10px] font-medium text-studio-subtle">
                    {mascotCopy.sizes[mascotStore.size].label}
                  </span>
                </div>
                <p class="truncate text-[11px] text-studio-muted">
                  {mascotStore.customGreeting || mascotCopy.expressions[mascotExpression].line}
                </p>
              </div>
            </div>

            <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <SettingRow
                title={copy.assistant.pureMonitorTitle}
                description={copy.assistant.pureMonitorDesc}
              >
                {#snippet control()}
                  <StudioSwitch
                    checked={themeStore.pureMonitorMode}
                    label={copy.assistant.pureMonitorAriaLabel}
                    onChange={(checked) => themeStore.setPureMonitorMode(checked)}
                  />
                {/snippet}
              </SettingRow>

              {#if resolvedPlatform.supportsDesktopMascot && mascotStore.desktopState.supported}
                <SettingRow
                  title={copy.assistant.floatingCompanionTitle}
                  description={copy.assistant.floatingCompanionDesc}
                >
                  {#snippet control()}
                    <StudioSwitch
                      checked={mascotStore.desktopPetOpen}
                      disabled={themeStore.pureMonitorMode}
                      label={copy.assistant.floatingCompanionAriaLabel}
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
              {/if}
            </div>
          </SectionCard>
        </div>
      {/if}

      {#if !__MM3A_MOBILE_BUILD__ && visibleSettingsCardIds.has('ambient_effects') && LazyAmbientEffectsCard}
        <div data-settings-card="ambient_effects" class="contents">
          <LazyAmbientEffectsCard />
        </div>
      {/if}
    </div>

  <!-- Tab 3: AI 助手 -->
  {:else if activeTab === 'ai'}
    <div data-testid="settings-tab-ai" class="space-y-4">
      <AiSettingsCard />
    </div>

  <!-- Tab 4: 通用与系统 -->
  {:else}
    <div data-testid="settings-tab-general" class="space-y-4">
      <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <SectionCard title={copy.language.title}>
          {#snippet icon()}
            <div class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
              <Languages class="h-4 w-4" />
            </div>
          {/snippet}

          <LiquidCardSelector
            items={languageCards}
            value={themeStore.locale}
            accent="cyan"
            columnsClass="grid-cols-2"
            cardClass="flex-row items-center justify-between px-3.5 py-2.5 text-left"
            ariaLabel={copy.language.title}
            dataAttrName="data-locale-id"
            slotName="settings-language"
            onSelect={(_, card) => themeStore.setLocale(card.localeId)}
          >
            {#snippet renderItem(card, selected)}
              <div class="flex w-full items-center justify-between gap-2">
                <div class="min-w-0">
                  <div class="truncate text-xs font-semibold text-studio-ink">{card.opt.label}</div>
                  <div class="mt-0.5 truncate text-[11px] text-studio-muted">{card.opt.nativeName}</div>
                </div>
                {#if selected}
                  <Check class="studio-check-pop h-4 w-4 shrink-0 text-accent-cyan" />
                {/if}
              </div>
            {/snippet}
          </LiquidCardSelector>
        </SectionCard>

        <SectionCard title={copy.communityRegion.title}>
          {#snippet icon()}
            <div class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-amber/35 bg-accent-amber/10 text-accent-amber">
              <Globe class="h-4 w-4" />
            </div>
          {/snippet}

          <LiquidCardSelector
            items={regionCards}
            value={themeStore.communityDefaultRegion}
            accent="amber"
            columnsClass="grid-cols-2"
            cardClass="flex-row items-center justify-between px-3 py-2.5 text-left text-xs font-medium"
            ariaLabel={copy.communityRegion.title}
            slotName="settings-community-region"
            onSelect={(_, card) => themeStore.setCommunityDefaultRegion(card.region)}
          >
            {#snippet renderItem(card, selected)}
              <div class="flex w-full items-center justify-between gap-2">
                <span class="truncate text-studio-ink">{card.label}</span>
                {#if selected}
                  <Check class="studio-check-pop h-3.5 w-3.5 shrink-0 text-accent-amber" />
                {/if}
              </div>
            {/snippet}
          </LiquidCardSelector>
        </SectionCard>
      </div>

      {#if visibleSettingsCardIds.has('window_and_tray')}
        <div data-settings-card="window_and_tray" class="contents">
          <SectionCard title={copy.windowAndTray.title}>
            {#snippet icon()}
              <div class="flex h-8 w-8 items-center justify-center rounded-[var(--studio-radius-control)] border border-accent-emerald/35 bg-accent-emerald/10 text-accent-emerald">
                <AppWindow class="h-4 w-4" />
              </div>
            {/snippet}

            <div class="grid grid-cols-1 gap-2 lg:grid-cols-2 lg:[&>:last-child:nth-child(odd)]:col-span-2">
              <SettingRow
                title={copy.windowAndTray.minimizeTitle}
                description={copy.windowAndTray.minimizeDesc}
              >
                {#snippet icon()}
                  <Minimize2 class="h-4 w-4 text-accent-emerald" />
                {/snippet}
                {#snippet control()}
                  <StudioSwitch
                    checked={themeStore.minimizeToTray}
                    label={copy.windowAndTray.minimizeAriaLabel}
                    onChange={(checked) => void themeStore.setMinimizeToTray(checked)}
                  />
                {/snippet}
              </SettingRow>

              <SettingRow
                title={copy.windowAndTray.launchAtLoginTitle}
                description={copy.windowAndTray.launchAtLoginDesc}
              >
                {#snippet icon()}
                  <Power class="h-4 w-4 text-accent-amber" />
                {/snippet}
                {#snippet control()}
                  <StudioSwitch
                    checked={themeStore.launchAtLogin}
                    label={copy.windowAndTray.launchAtLoginAriaLabel}
                    onChange={(checked) => themeStore.setLaunchAtLogin(checked)}
                  />
                {/snippet}
              </SettingRow>

              <SettingRow
                title={copy.windowAndTray.autoReconnectTitle}
                description={copy.windowAndTray.autoReconnectDesc}
              >
                {#snippet icon()}
                  <RefreshCw class="h-4 w-4 text-accent-cyan" />
                {/snippet}
                {#snippet control()}
                  <StudioSwitch
                    checked={themeStore.autoReconnectOnWake}
                    label={copy.windowAndTray.autoReconnectAriaLabel}
                    onChange={(checked) => themeStore.setAutoReconnectOnWake(checked)}
                  />
                {/snippet}
              </SettingRow>

              <SettingRow
                title={copy.windowAndTray.popoverPinnedTitle}
                description={copy.windowAndTray.popoverPinnedDesc}
              >
                {#snippet icon()}
                  <Pin class="h-4 w-4 text-accent-cyan" />
                {/snippet}
                {#snippet control()}
                  <StudioSwitch
                    checked={themeStore.popoverPinned}
                    label={copy.windowAndTray.popoverPinnedAriaLabel}
                    onChange={(checked) => themeStore.setPopoverPinned(checked)}
                  />
                {/snippet}
              </SettingRow>

              <SettingRow
                title={copy.windowAndTray.popoverAutoHideTitle}
                description={copy.windowAndTray.popoverAutoHideDesc}
              >
                {#snippet icon()}
                  <EyeOff class="h-4 w-4 text-studio-muted" />
                {/snippet}
                {#snippet control()}
                  <StudioSwitch
                    checked={themeStore.popoverAutoHideOnBlur}
                    label={copy.windowAndTray.popoverAutoHideAriaLabel}
                    onChange={(checked) => themeStore.setPopoverAutoHideOnBlur(checked)}
                  />
                {/snippet}
              </SettingRow>
            </div>
          </SectionCard>
        </div>
      {/if}

      <NotificationSettingsCard />
      <AppUpdateCard />
      <DataBackupCard />

      {#if !__MM3A_MOBILE_BUILD__ && visibleSettingsCardIds.has('linux_usb_auth') && LazyLinuxUsbAuthCard}
        <div data-settings-card="linux_usb_auth" class="contents">
          <LazyLinuxUsbAuthCard variant="card" />
        </div>
      {/if}
    </div>
  {/if}

  <OnboardingEntryCard />
  <GlossaryEntryCard />
</PageContainer>

<!-- 自定义主题编辑器弹窗（取代内联撑爆布局） -->
<AppModal
  open={editorOpen}
  onOpenChange={(next) => {
    if (!next) closeThemeEditor();
  }}
  title={editingTheme ? copy.themes.editor.editTitle : copy.themes.editor.createTitle}
  subtitle={copy.themes.editor.livePreviewBadge}
  maxWidth="lg"
>
  {#snippet icon()}
    <Palette class="h-4 w-4 text-accent-cyan" />
  {/snippet}

  {#if editorOpen}
    <CustomThemeEditor
      {editingTheme}
      onSaved={() => {
        editorOpen = false;
        editingTheme = null;
      }}
      onCancel={closeThemeEditor}
    />
  {/if}
</AppModal>

<!-- 导入主题 JSON 弹窗 -->
<AppModal
  open={importOpen}
  onOpenChange={(next) => {
    importOpen = next;
    if (!next) importError = null;
  }}
  title={copy.themes.importDialogTitle}
  maxWidth="md"
>
  {#snippet icon()}
    <Upload class="h-4 w-4 text-accent-cyan" />
  {/snippet}

  <div class="space-y-2.5">
    <textarea
      rows="5"
      bind:value={importJsonText}
      oninput={() => (importError = null)}
      placeholder={copy.themes.importPlaceholder}
      class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg p-2.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
    ></textarea>
    {#if importError}
      <p
        role="alert"
        class="rounded-[var(--studio-radius-control)] border border-accent-rose/50 bg-accent-rose/10 px-2.5 py-1.5 text-xs text-accent-rose"
      >
        {importError}
      </p>
    {/if}
  </div>

  {#snippet footer()}
    <button
      type="button"
      onclick={() => {
        importOpen = false;
        importError = null;
      }}
      class="studio-btn-secondary studio-focus-ring rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3.5 py-1.5 text-xs text-studio-muted hover:text-studio-ink"
    >
      {copy.themes.importCancelButton}
    </button>
    <button
      type="button"
      onclick={handleImportTheme}
      class="studio-btn-primary studio-focus-ring rounded-full bg-accent-amber px-4 py-1.5 text-xs font-semibold text-studio-on-accent"
    >
      {copy.themes.importConfirmButton}
    </button>
  {/snippet}
</AppModal>
