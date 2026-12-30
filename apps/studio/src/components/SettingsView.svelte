<script lang="ts">
import {
  AppWindow,
  Check,
  Copy,
  Globe,
  ImagePlus,
  Languages,
  Monitor,
  Palette,
  Pencil,
  Plus,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Upload,
} from '@lucide/svelte';
import type { Component } from 'svelte';
import {
  BUILTIN_THEME_PALETTES,
  COMMUNITY_REGIONS,
  MASCOT_LIMITS,
  MASCOT_PERSONA_IDS,
  MASCOT_SIZES,
} from '../lib/constants';
import { SUPPORTED_LOCALES } from '../lib/i18n';
import { handleAvatarFileInputEvent } from '../lib/mascot-avatar';
import { resolveSettingsCards } from '../lib/platform-registry';
import { deviceStore, i18nStore, mascotStore, otaStore, themeStore } from '../lib/stores';
import type {
  CustomThemeDefinition,
  MascotExpression,
  MascotPersonaId,
  StudioThemeId,
} from '../lib/types';
import AiSettingsCard from './AiSettingsCard.svelte';
import CustomThemeEditor from './CustomThemeEditor.svelte';
import DataBackupCard from './DataBackupCard.svelte';
import GlassSurfaceCard from './GlassSurfaceCard.svelte';
import NotificationSettingsCard from './NotificationSettingsCard.svelte';
import StudioSwitch from './StudioSwitch.svelte';
import {
  LiquidCardSelector,
  LiquidGlassSegment,
  PageContainer,
  SectionCard,
  SettingRow,
  StudioSlider,
} from './ui';

let editorOpen = $state(false);
let editingTheme = $state<CustomThemeDefinition | null>(null);
let importOpen = $state(false);
let importJsonText = $state('');
let importError = $state<string | null>(null);
let avatarInput = $state<HTMLInputElement | null>(null);

const mascotSizeItems = MASCOT_SIZES.map((sz) => ({ id: sz }));

let LazyAmbientEffectsCard = $state.raw<Component | null>(null);
let LazyLinuxUsbAuthCard = $state.raw<Component<{ variant?: 'inline' | 'card' }> | null>(null);
let LazyMascotCharacter = $state.raw<Component<{
  persona: MascotPersonaId;
  expression: MascotExpression;
  customAvatar?: string | null;
  vuLevel?: number;
  audioReactive?: boolean;
  tapped?: boolean;
  ariaLabel?: string;
}> | null>(null);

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

$effect(() => {
  if (__MM3A_MOBILE_BUILD__) return;
  if (visibleSettingsCardIds.has('ambient_effects') && !LazyAmbientEffectsCard) {
    void import('./AmbientEffectsCard.svelte').then((mod) => {
      LazyAmbientEffectsCard = mod.default;
    });
  }
  if (visibleSettingsCardIds.has('linux_usb_auth') && !LazyLinuxUsbAuthCard) {
    void import('./LinuxUsbAuthCard.svelte').then((mod) => {
      LazyLinuxUsbAuthCard = mod.default;
    });
  }
  if (visibleSettingsCardIds.has('desktop_mascot') && !LazyMascotCharacter) {
    void import('./mascot/MascotCharacter.svelte').then((mod) => {
      LazyMascotCharacter = mod.default;
    });
  }
});

let m = $derived(i18nStore.m);
let copy = $derived(m.settings);

let visibleBuiltinIds = $derived<readonly StudioThemeId[]>(
  themeStore.overdriveUnlocked
    ? ['starlight-monitor', 'sakura-sky', 'vdsf-overdrive']
    : ['starlight-monitor', 'sakura-sky'],
);

let builtinThemeCards = $derived(
  visibleBuiltinIds.map((id) => ({
    id,
    palette: BUILTIN_THEME_PALETTES[id],
    itemCopy: m.common.theme.items[id],
    isActive: themeStore.activeThemeId === id,
  })),
);

let customThemeCards = $derived(
  themeStore.customThemes.map((custom) => ({
    custom,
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

let avatarErrorMessage = $derived(
  mascotStore.avatarErrorCode ? m.easterEggs.avatarErrors[mascotStore.avatarErrorCode] : null,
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
let floatingOpacityPercent = $derived(Math.round(mascotStore.floatingOpacity * 100));
let mascotPersonaCards = $derived(
  MASCOT_PERSONA_IDS.map((pid) => ({
    id: pid,
    pid,
    copy: mascotCopy.personas[pid],
    active: mascotStore.persona === pid,
  })),
);
let systemSchemeLabel = $derived(
  themeStore.systemScheme === 'light' ? copy.themes.lightSchemeLabel : copy.themes.darkSchemeLabel,
);

function openCreateTheme(): void {
  editingTheme = null;
  importOpen = false;
  editorOpen = true;
}

function openEditTheme(def: CustomThemeDefinition): void {
  editingTheme = def;
  importOpen = false;
  editorOpen = true;
}

async function handleExportTheme(id: string): Promise<void> {
  const jsonText = themeStore.exportCustomThemeJson(id);
  if (!jsonText) return;
  if (typeof navigator !== 'undefined' && navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(jsonText);
    } catch {
      // 剪贴板不可用时退回下载文件。
    }
  }
}

function handleImportTheme(): void {
  const res = themeStore.importCustomThemeJson(importJsonText);
  if (!res.ok) {
    const errs = copy.themes.editor.validationErrors;
    if (res.errorCode === 'invalid_json') {
      importError = errs.invalid_json;
    } else if (res.errorCode === 'invalid_name') {
      importError = errs.invalid_name;
    } else if (res.errorCode === 'invalid_base_scheme') {
      importError = errs.invalid_base_scheme;
    } else {
      importError = errs.invalid_token(res.invalidField ?? 'color');
    }
    return;
  }
  importError = null;
  importJsonText = '';
  importOpen = false;
}

function handleAvatarSelected(event: Event): void {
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

<PageContainer>
  <!-- 分区 1：外观与可扩展主题工坊 -->
  <SectionCard
    headingLevel="h2"
    title={copy.themes.title}
    subtitle={copy.themes.subtitle}
    class="space-y-4"
  >
    {#snippet icon()}
      <div class="flex h-9 w-9 items-center justify-center rounded-xl border border-accent-rose/35 bg-accent-rose/10 text-accent-rose">
        <Palette class="h-4 w-4" />
      </div>
    {/snippet}

    {#snippet headerRight()}
      <button
        type="button"
        onclick={() => {
          editorOpen = false;
          importError = null;
          importOpen = !importOpen;
        }}
        class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
      >
        <Upload class="h-3.5 w-3.5 text-accent-cyan" />
        <span>{copy.themes.importJsonButton}</span>
      </button>

      <button
        type="button"
        data-testid="new-custom-theme-btn"
        onclick={openCreateTheme}
        class="studio-btn-primary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent"
      >
        <Plus class="h-3.5 w-3.5" />
        <span>{copy.themes.newThemeButton}</span>
      </button>
    {/snippet}

    {#if editorOpen}
      <CustomThemeEditor
        {editingTheme}
        onSaved={() => {
          editorOpen = false;
          editingTheme = null;
        }}
        onCancel={() => {
          editorOpen = false;
          editingTheme = null;
        }}
      />
    {/if}

    {#if importOpen}
      <div class="space-y-2.5 rounded-2xl border border-accent-cyan/45 bg-studio-bg/90 p-3.5">
        <h4 class="text-xs font-semibold text-studio-ink">{copy.themes.importDialogTitle}</h4>
        <textarea
          rows="5"
          bind:value={importJsonText}
          oninput={() => (importError = null)}
          placeholder={copy.themes.importPlaceholder}
          class="w-full rounded-xl border border-studio-border bg-studio-surface p-2.5 font-mono text-xs text-studio-ink placeholder:text-studio-subtle"
        ></textarea>
        {#if importError}
          <p
            role="alert"
            class="rounded-lg border border-accent-rose/50 bg-accent-rose/10 px-2.5 py-1.5 text-xs text-accent-rose"
          >
            {importError}
          </p>
        {/if}
        <div class="flex items-center justify-end gap-2">
          <button
            type="button"
            onclick={() => {
              importOpen = false;
              importError = null;
            }}
            class="studio-btn-secondary studio-focus-ring rounded-xl border border-studio-border bg-studio-surface px-3 py-1.5 text-xs text-studio-muted hover:text-studio-ink"
          >
            {copy.themes.importCancelButton}
          </button>
          <button
            type="button"
            onclick={handleImportTheme}
            class="studio-btn-primary studio-focus-ring rounded-xl bg-accent-amber px-3.5 py-1.5 text-xs font-semibold text-studio-on-accent"
          >
            {copy.themes.importConfirmButton}
          </button>
        </div>
      </div>
    {/if}

    <!-- 跟随系统主题（默认开启，一键切换自动/手动锁定） -->
    <SettingRow
      surface="subtle"
      title={copy.themes.followSystemTitle}
      description={copy.themes.followSystemDesc}
    >
      {#snippet icon()}
        <div
          class={`flex h-8 w-8 items-center justify-center rounded-lg border ${
            themeStore.followSystem
              ? 'border-accent-cyan/45 bg-accent-cyan/12 text-accent-cyan'
              : 'border-studio-border-soft bg-studio-surface text-studio-subtle'
          }`}
        >
          <Monitor class="h-4 w-4" />
        </div>
      {/snippet}
      {#snippet badge()}
        <span
          class={`rounded-md border px-1.5 py-0.5 text-[10px] font-medium ${
            themeStore.followSystem
              ? 'border-accent-cyan/40 bg-accent-cyan/12 text-accent-cyan'
              : 'border-studio-border bg-studio-surface text-studio-muted'
          }`}
        >
          {themeStore.followSystem
            ? copy.themes.followSystemActiveBadge(systemSchemeLabel)
            : copy.themes.manualModeBadge}
        </span>
      {/snippet}
      {#snippet control()}
        <StudioSwitch
          checked={themeStore.followSystem}
          label={copy.themes.followSystemAriaLabel}
          onChange={(checked) => themeStore.setFollowSystem(checked)}
        />
      {/snippet}
    </SettingRow>

    <div class="space-y-2">
      <h3 class="text-xs font-semibold text-studio-muted">{copy.themes.builtinHeading}</h3>
      <LiquidCardSelector
        items={builtinThemeCards}
        value={themeStore.activeThemeId}
        accent="amber"
        columnsClass="grid-cols-1 sm:grid-cols-2 lg:grid-cols-3"
        cardClass="items-start p-3.5 text-left"
        ariaLabel={copy.themes.builtinHeading}
        dataAttrName="data-theme-card-id"
        slotName="settings-builtin-themes"
        onSelect={(id) => themeStore.selectTheme(id)}
      >
        {#snippet renderItem(card, selected)}
          <div class="mb-2.5 flex w-full items-center justify-between gap-2">
            <div class="flex items-center gap-1.5">
              <span
                class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                style={`background:${card.palette.tokens.bg}`}
              ></span>
              <span
                class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                style={`background:${card.palette.tokens.panel}`}
              ></span>
              <span
                class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                style={`background:${card.palette.tokens.accentCyan}`}
              ></span>
              <span
                class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                style={`background:${card.palette.tokens.accentRose}`}
              ></span>
              <span
                class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                style={`background:${card.palette.tokens.accentAmber}`}
              ></span>
            </div>

            {#if selected}
              <span class="studio-check-pop inline-flex items-center gap-1 rounded-md bg-accent-amber/20 px-1.5 py-0.5 text-[10px] font-semibold text-accent-amber">
                <Check class="h-3 w-3" />
                <span>{copy.themes.activeBadge}</span>
              </span>
            {:else}
              <span class="text-[10px] text-studio-subtle">
                {card.palette.baseScheme === 'light'
                  ? copy.themes.lightSchemeLabel
                  : copy.themes.darkSchemeLabel}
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
        <p class="rounded-xl border border-dashed border-studio-border bg-studio-bg/60 px-3.5 py-3 text-xs text-studio-muted">
          {copy.themes.emptyCustomHint}
        </p>
      {:else}
        <div
          data-liquid-segment-slot="settings-custom-themes"
          class="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3"
        >
          {#each customThemeCards as entry (entry.custom.id)}
            <div
              class={`flex flex-col justify-between rounded-xl border p-3.5 transition-[background-color,border-color,box-shadow] duration-150 ${
                entry.isActive
                  ? 'border-accent-amber/75 bg-accent-amber/10'
                  : 'border-studio-border bg-studio-surface'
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
                      style={`background:${entry.custom.tokens.bg}`}
                    ></span>
                    <span
                      class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                      style={`background:${entry.custom.tokens.panel}`}
                    ></span>
                    <span
                      class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                      style={`background:${entry.custom.tokens.accentCyan}`}
                    ></span>
                    <span
                      class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                      style={`background:${entry.custom.tokens.accentRose}`}
                    ></span>
                    <span
                      class="h-4 w-4 rounded-full ring-1 ring-studio-border/80"
                      style={`background:${entry.custom.tokens.accentAmber}`}
                    ></span>
                  </div>

                  {#if entry.isActive}
                    <span class="inline-flex items-center gap-1 rounded-md bg-accent-amber/20 px-1.5 py-0.5 text-[10px] font-semibold text-accent-amber">
                      <Check class="h-3 w-3" />
                      <span>{copy.themes.activeBadge}</span>
                    </span>
                  {:else}
                    <span class="text-[10px] text-studio-subtle">
                      {entry.custom.baseScheme === 'light'
                        ? copy.themes.lightSchemeLabel
                        : copy.themes.darkSchemeLabel}
                    </span>
                  {/if}
                </div>

                <div class="truncate text-xs font-semibold text-studio-ink">{entry.custom.name}</div>
              </button>

              <div class="mt-3 flex items-center justify-end gap-1.5 border-t border-studio-border-soft pt-2.5">
                <button
                  type="button"
                  onclick={() => openEditTheme(entry.custom)}
                  class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 text-[11px] text-studio-muted hover:text-studio-ink"
                >
                  <Pencil class="h-3 w-3" />
                  <span>{copy.themes.editButton}</span>
                </button>
                <button
                  type="button"
                  onclick={() => void handleExportTheme(entry.custom.id)}
                  class="inline-flex items-center gap-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 text-[11px] text-studio-muted hover:text-studio-ink"
                >
                  <Copy class="h-3 w-3" />
                  <span>{copy.themes.exportButton}</span>
                </button>
                <button
                  type="button"
                  onclick={() => themeStore.deleteCustomTheme(entry.custom.id)}
                  class="inline-flex items-center gap-1 rounded-lg border border-accent-rose/40 bg-accent-rose/10 px-2 py-1 text-[11px] text-accent-rose hover:bg-accent-rose/20"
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

    <GlassSurfaceCard embedded />
  </SectionCard>

  <!-- 氛围外观特效与节日彩蛋（按平台能力注册表裁剪） -->
  {#if !__MM3A_MOBILE_BUILD__ && visibleSettingsCardIds.has('ambient_effects') && LazyAmbientEffectsCard}
    <div data-settings-card="ambient_effects" class="contents">
      <LazyAmbientEffectsCard />
    </div>
  {/if}

  <!-- 分区 3：Linux USB 设备授权（仅 Linux 桌面展示） -->
  {#if !__MM3A_MOBILE_BUILD__ && visibleSettingsCardIds.has('linux_usb_auth') && LazyLinuxUsbAuthCard}
    <div data-settings-card="linux_usb_auth" class="contents">
      <LazyLinuxUsbAuthCard variant="card" />
    </div>
  {/if}

  <!-- 分区 3：系统通知与提示管理 -->
  <NotificationSettingsCard />

  <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
    <!-- 分区 2：界面语言 -->
    <SectionCard title={copy.language.title} subtitle={copy.language.subtitle}>
      {#snippet icon()}
        <div class="flex h-9 w-9 items-center justify-center rounded-xl border border-accent-cyan/35 bg-accent-cyan/10 text-accent-cyan">
          <Languages class="h-4 w-4" />
        </div>
      {/snippet}

      <LiquidCardSelector
        items={languageCards}
        value={themeStore.locale}
        accent="cyan"
        columnsClass="grid-cols-1 sm:grid-cols-2"
        cardClass="flex-row items-center justify-between px-3.5 py-3 text-left"
        ariaLabel={copy.language.title}
        dataAttrName="data-locale-id"
        slotName="settings-language"
        onSelect={(_, card) => themeStore.setLocale(card.localeId)}
      >
        {#snippet renderItem(card, selected)}
          <div class="flex w-full items-center justify-between gap-2">
            <div>
              <div class="text-xs font-semibold text-studio-ink">{card.opt.label}</div>
              <div class="mt-0.5 text-[11px] text-studio-muted">{card.opt.nativeName}</div>
            </div>
            {#if selected}
              <Check class="studio-check-pop h-4 w-4 shrink-0 text-accent-cyan" />
            {/if}
          </div>
        {/snippet}
      </LiquidCardSelector>
    </SectionCard>

    <!-- 分区 6：水月雨官方社区默认区域 -->
    <SectionCard title={copy.communityRegion.title} subtitle={copy.communityRegion.subtitle}>
      {#snippet icon()}
        <div class="flex h-9 w-9 items-center justify-center rounded-xl border border-accent-amber/35 bg-accent-amber/10 text-accent-amber">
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

    <!-- 分区 4：窗口、托盘与系统集成（按平台能力注册表裁剪） -->
    {#if visibleSettingsCardIds.has('window_and_tray')}
      <div data-settings-card="window_and_tray" class="contents">
      <SectionCard title={copy.windowAndTray.title} subtitle={copy.windowAndTray.subtitle}>
        {#snippet icon()}
          <div class="flex h-9 w-9 items-center justify-center rounded-xl border border-accent-emerald/35 bg-accent-emerald/10 text-accent-emerald">
            <AppWindow class="h-4 w-4" />
          </div>
        {/snippet}

        <div class="space-y-2">
          <SettingRow
            title={copy.windowAndTray.minimizeTitle}
            description={copy.windowAndTray.minimizeDesc}
          >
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
            {#snippet control()}
              <StudioSwitch
                checked={themeStore.launchAtLogin}
                label={copy.windowAndTray.launchAtLoginAriaLabel}
                onChange={(checked) => themeStore.setLaunchAtLogin(checked)}
              />
            {/snippet}
          </SettingRow>

          <SettingRow
            title={copy.windowAndTray.popoverPinnedTitle}
            description={copy.windowAndTray.popoverPinnedDesc}
          >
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

    <!-- 分区 5：声学助教与纯净监听（按平台能力注册表裁剪） -->
    {#if !__MM3A_MOBILE_BUILD__ && visibleSettingsCardIds.has('desktop_mascot')}
    <div data-settings-card="desktop_mascot" class="contents">
    <SectionCard title={copy.assistant.title} subtitle={copy.assistant.subtitle}>
      {#snippet icon()}
        <div class="flex h-9 w-9 items-center justify-center rounded-xl border border-accent-rose/35 bg-accent-rose/10 text-accent-rose">
          <Sparkles class="h-4 w-4" />
        </div>
      {/snippet}

      {#snippet headerRight()}
        <button
          type="button"
          onclick={() => mascotStore.openCustomizer()}
          class="studio-btn-glass studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-surface px-2.5 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
        >
          <SlidersHorizontal class="h-3.5 w-3.5 text-accent-rose" />
          <span>{copy.assistant.openStudioButton}</span>
        </button>
      {/snippet}

      <div class="space-y-3">
        <!-- 实时看板娘预览条 -->
        <div class="flex items-center gap-3 rounded-xl border border-studio-border-soft bg-studio-bg/80 p-3">
          <button
            type="button"
            onclick={() => mascotStore.triggerTapReaction()}
            aria-label={mascotCopy.slot.tapMascotAriaLabel}
            class="h-16 w-16 shrink-0 cursor-pointer rounded-full transition-transform hover:scale-105 focus-visible:outline-2 focus-visible:outline-accent-cyan"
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
              <span class="rounded bg-accent-rose/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-accent-rose">
                {mascotCopy.expressions[mascotExpression].chip}
              </span>
              <span class="rounded border border-studio-border bg-studio-surface px-1.5 py-0.5 font-mono text-[10px] text-studio-subtle">
                {mascotCopy.sizes[mascotStore.size].detail}
              </span>
            </div>
            <p class="line-clamp-2 text-[11px] leading-snug text-studio-muted">
              {mascotStore.customGreeting || mascotCopy.expressions[mascotExpression].line}
            </p>
          </div>
        </div>

        <!-- 3 套内置原创角色卡片 -->
        <div class="space-y-1.5">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-semibold text-studio-ink">{copy.assistant.personaTitle}</span>
            <button
              type="button"
              onclick={() => mascotStore.resetDefaults()}
              class="inline-flex items-center gap-1 rounded-lg px-2 py-0.5 text-[11px] text-studio-muted transition-colors hover:bg-studio-surface hover:text-studio-ink"
            >
              <RotateCcw class="h-3 w-3" />
              <span>{copy.assistant.resetConfigButton}</span>
            </button>
          </div>
          <LiquidCardSelector
            items={mascotPersonaCards}
            value={mascotStore.persona}
            accent="amber"
            columnsClass="grid-cols-3"
            cardClass="items-center p-2 text-center"
            ariaLabel={copy.assistant.personaTitle}
            slotName="settings-mascot-personas"
            onSelect={(_, card) => mascotStore.setPersona(card.pid)}
          >
            {#snippet renderItem(card)}
              <div class="h-12 w-12">
                {#if LazyMascotCharacter}
                  <LazyMascotCharacter
                    persona={card.pid}
                    expression="calm"
                    audioReactive={false}
                    ariaLabel={card.copy.name}
                  />
                {/if}
              </div>
              <span class="mt-1 truncate text-[11px] font-semibold text-studio-ink">
                {card.copy.shortName}
              </span>
            {/snippet}
          </LiquidCardSelector>
        </div>

        <!-- 爱称与专属台词 -->
        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <label class="block space-y-1">
            <span class="text-[11px] font-medium text-studio-muted">{copy.assistant.nameTitle}</span>
            <input
              type="text"
              maxlength={MASCOT_LIMITS.NAME_MAX_LEN}
              value={mascotStore.name}
              oninput={(e) => mascotStore.setName((e.currentTarget as HTMLInputElement).value)}
              placeholder={copy.assistant.namePlaceholder}
              class="w-full rounded-xl border border-studio-border bg-studio-bg px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan focus:outline-none"
            />
          </label>
          <label class="block space-y-1">
            <span class="text-[11px] font-medium text-studio-muted">
              {copy.assistant.customGreetingTitle}
            </span>
            <input
              type="text"
              maxlength={MASCOT_LIMITS.CUSTOM_GREETING_MAX_LEN}
              value={mascotStore.customGreeting}
              oninput={(e) =>
                mascotStore.setCustomGreeting((e.currentTarget as HTMLInputElement).value)}
              placeholder={copy.assistant.customGreetingPlaceholder}
              class="w-full rounded-xl border border-studio-border bg-studio-bg px-2.5 py-1.5 text-xs text-studio-ink placeholder:text-studio-subtle focus:border-accent-cyan focus:outline-none"
            />
          </label>
        </div>

        <!-- 侧栏尺寸档位 -->
        <div class="space-y-1.5">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-medium text-studio-ink">{copy.assistant.sizeTitle}</span>
            <span class="text-[11px] text-studio-subtle">{copy.assistant.sizeDesc}</span>
          </div>
          <LiquidGlassSegment
            items={mascotSizeItems}
            value={mascotStore.size}
            role="radiogroup"
            ariaLabel={copy.assistant.sizeTitle}
            slotName="settings-mascot-size"
            accent="cyan"
            trackClass="gap-1 p-1"
            itemClass="flex flex-col items-center justify-center rounded-lg px-2 py-1.5 text-center"
            onChange={(sz) => mascotStore.setSize(sz)}
          >
            {#snippet item({ item: entry, active })}
              <div class={`text-xs font-semibold ${active ? 'text-studio-ink' : 'text-studio-muted'}`}>
                {mascotCopy.sizes[entry.id].label}
              </div>
              <div class="font-mono text-[10px] text-studio-subtle">
                {mascotCopy.sizes[entry.id].detail}
              </div>
            {/snippet}
          </LiquidGlassSegment>
        </div>

        <!-- 本地自定义头像 -->
        <div class="rounded-xl border border-studio-border-soft bg-studio-surface p-3">
          <SettingRow
            surface="plain"
            title={copy.assistant.avatarTitle}
            description={copy.assistant.avatarDesc}
          >
            {#snippet control()}
              <button
                type="button"
                onclick={() => avatarInput?.click()}
                class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1.5 rounded-xl border border-studio-border bg-studio-bg px-3 py-1.5 text-xs font-medium text-studio-ink hover:bg-studio-elevated"
              >
                <ImagePlus class="h-3.5 w-3.5 text-accent-cyan" />
                <span>{copy.assistant.uploadAvatarButton}</span>
              </button>
              {#if mascotStore.customAvatar}
                <button
                  type="button"
                  onclick={() => mascotStore.setCustomAvatar(null)}
                  class="studio-btn-secondary studio-focus-ring inline-flex items-center gap-1 rounded-xl border border-studio-border bg-studio-bg px-2.5 py-1.5 text-xs text-studio-muted hover:text-studio-ink"
                >
                  <RotateCcw class="h-3.5 w-3.5" />
                  <span>{copy.assistant.resetAvatarButton}</span>
                </button>
              {/if}
            {/snippet}
          </SettingRow>

          <input
            bind:this={avatarInput}
            type="file"
            accept="image/png,image/webp,image/svg+xml,image/jpeg"
            onchange={handleAvatarSelected}
            class="hidden"
          />

          {#if avatarErrorMessage}
            <p class="mt-2 rounded-lg border border-accent-rose/40 bg-accent-rose/10 px-2.5 py-1.5 text-[11px] text-accent-rose">
              {avatarErrorMessage}
            </p>
          {/if}
        </div>

        <!-- 互动、悬浮伴侣与纯净监听总开关 -->
        <div class="space-y-2">
          <SettingRow
            title={copy.assistant.audioReactiveTitle}
            description={copy.assistant.audioReactiveDesc}
          >
            {#snippet control()}
              <StudioSwitch
                checked={mascotStore.audioReactive}
                label={copy.assistant.audioReactiveAriaLabel}
                onChange={(checked) => mascotStore.setAudioReactive(checked)}
              />
            {/snippet}
          </SettingRow>

          <SettingRow
            title={copy.assistant.interactiveBubbleTitle}
            description={copy.assistant.interactiveBubbleDesc}
          >
            {#snippet control()}
              <StudioSwitch
                checked={mascotStore.interactiveBubble}
                label={copy.assistant.interactiveBubbleAriaLabel}
                onChange={(checked) => mascotStore.setInteractiveBubble(checked)}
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

            {#if mascotStore.desktopPetOpen}
              <div class="rounded-xl border border-studio-border-soft bg-studio-surface px-3.5 py-2.5">
                <div class="flex items-center justify-between text-xs">
                  <span class="font-medium text-studio-ink">{copy.assistant.floatingOpacityTitle}</span>
                  <span class="font-mono text-xs text-accent-cyan tabular-nums">
                    {floatingOpacityPercent}%
                  </span>
                </div>
                <StudioSlider
                  min={MASCOT_LIMITS.FLOATING_OPACITY_MIN}
                  max={MASCOT_LIMITS.FLOATING_OPACITY_MAX}
                  step={0.01}
                  value={mascotStore.floatingOpacity}
                  ariaLabel={copy.assistant.floatingOpacityTitle}
                  accentColor="var(--color-accent-cyan)"
                  class="mt-1.5"
                  oninput={(val) => mascotStore.setFloatingOpacity(val)}
                />
              </div>
            {/if}
          {/if}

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
        </div>
      </div>
    </SectionCard>
    </div>
    {/if}
  </div>

  <!-- 分区 7：AI 声学辅助与桌宠对话配置 -->
  <AiSettingsCard />

  <!-- 分区 8：本地数据备份与跨设备恢复 -->
  <DataBackupCard />
</PageContainer>
