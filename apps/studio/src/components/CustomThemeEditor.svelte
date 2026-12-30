<script lang="ts">
import { Check, Moon, Palette, Sun, X } from '@lucide/svelte';
import { onDestroy } from 'svelte';
import {
  BUILTIN_THEME_PALETTES,
  CUSTOM_THEME_TOKEN_KEYS,
  DEFAULT_THEME_ID,
} from '../lib/constants';
import { i18nStore, themeStore } from '../lib/stores';
import {
  type CustomThemeDefinition,
  type CustomThemeTokens,
  isCustomThemeTokens,
  isValidHexColor,
  type StudioThemeId,
  type ThemeBaseScheme,
} from '../lib/types';
import { LiquidGlassSegment } from './ui';

const BASE_SCHEME_ITEMS: ReadonlyArray<{ id: ThemeBaseScheme }> = [{ id: 'dark' }, { id: 'light' }];

interface Props {
  editingTheme: CustomThemeDefinition | null;
  onSaved: () => void;
  onCancel: () => void;
}

let { editingTheme, onSaved, onCancel }: Props = $props();

let name = $state('');
let baseScheme = $state<ThemeBaseScheme>('light');
let tokens = $state<CustomThemeTokens>({ ...BUILTIN_THEME_PALETTES[DEFAULT_THEME_ID].tokens });
let validationError = $state<string | null>(null);
let initializedForId = $state<string | null | undefined>(undefined);

$effect(() => {
  const targetKey = editingTheme?.id ?? null;
  if (initializedForId === targetKey) return;
  initializedForId = targetKey;
  if (editingTheme) {
    name = editingTheme.name;
    baseScheme = editingTheme.baseScheme;
    tokens = { ...editingTheme.tokens };
  } else {
    const active = themeStore.getActivePalette();
    name = '';
    baseScheme = active.baseScheme;
    tokens = { ...active.tokens };
  }
  validationError = null;
});

let m = $derived(i18nStore.m);
let editorCopy = $derived(m.settings.themes.editor);
let tokenEntries = $derived(
  CUSTOM_THEME_TOKEN_KEYS.map((key) => {
    const value = tokens[key];
    return {
      key,
      label: editorCopy.tokenNames[key],
      value,
      valid: isValidHexColor(value),
    };
  }),
);

function syncLivePreview(): void {
  if (isCustomThemeTokens(tokens)) {
    themeStore.previewCustomTheme(baseScheme, tokens);
  }
}

$effect(() => {
  syncLivePreview();
});

onDestroy(() => {
  themeStore.clearCustomThemePreview();
});

function cloneBuiltin(id: StudioThemeId): void {
  const palette = BUILTIN_THEME_PALETTES[id];
  baseScheme = palette.baseScheme;
  tokens = { ...palette.tokens };
  validationError = null;
}

function setTokenValue(key: keyof CustomThemeTokens, value: string): void {
  tokens = {
    ...tokens,
    [key]: value,
  };
  validationError = null;
}

function formatMutationError(
  errorCode: 'invalid_json' | 'invalid_name' | 'invalid_base_scheme' | 'invalid_token',
  invalidField?: string,
): string {
  switch (errorCode) {
    case 'invalid_json':
      return editorCopy.validationErrors.invalid_json;
    case 'invalid_name':
      return editorCopy.validationErrors.invalid_name;
    case 'invalid_base_scheme':
      return editorCopy.validationErrors.invalid_base_scheme;
    case 'invalid_token': {
      const label =
        invalidField && invalidField in editorCopy.tokenNames
          ? editorCopy.tokenNames[invalidField as keyof CustomThemeTokens]
          : (invalidField ?? 'color');
      return editorCopy.validationErrors.invalid_token(label);
    }
  }
}

function handleSave(): void {
  const result = editingTheme
    ? themeStore.updateCustomTheme({
        id: editingTheme.id,
        name,
        baseScheme,
        tokens,
      })
    : themeStore.createCustomTheme({
        name,
        baseScheme,
        tokens,
      });

  if (!result.ok) {
    validationError = formatMutationError(result.errorCode, result.invalidField);
    return;
  }
  validationError = null;
  onSaved();
}

function handleCancel(): void {
  themeStore.clearCustomThemePreview();
  onCancel();
}
</script>

<div class="space-y-4 rounded-2xl border border-accent-cyan/45 bg-studio-bg/90 p-4">
  <div class="flex flex-wrap items-center justify-between gap-2 border-b border-studio-border-soft pb-3">
    <div class="flex items-center gap-2">
      <Palette class="h-4 w-4 text-accent-cyan" />
      <h4 class="text-sm font-semibold text-studio-ink">
        {editingTheme ? editorCopy.editTitle : editorCopy.createTitle}
      </h4>
      <span class="rounded-md border border-accent-cyan/40 bg-accent-cyan/12 px-2 py-0.5 text-[10px] font-medium text-accent-cyan">
        {editorCopy.livePreviewBadge}
      </span>
    </div>

    <button
      type="button"
      onclick={handleCancel}
      aria-label={editorCopy.cancelButton}
      class="rounded-lg p-1 text-studio-subtle transition-colors hover:bg-studio-panel hover:text-studio-ink"
    >
      <X class="h-4 w-4" />
    </button>
  </div>

  <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
    <div>
      <label for="custom-theme-name" class="mb-1 block text-xs font-medium text-studio-muted">
        {editorCopy.nameLabel}
      </label>
      <input
        id="custom-theme-name"
        type="text"
        maxlength="32"
        bind:value={name}
        oninput={() => (validationError = null)}
        placeholder={editorCopy.namePlaceholder}
        class="w-full rounded-xl border border-studio-border bg-studio-surface px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle"
      />
    </div>

    <div>
      <span class="mb-1 block text-xs font-medium text-studio-muted">
        {editorCopy.baseSchemeLabel}
      </span>
      <LiquidGlassSegment
        items={BASE_SCHEME_ITEMS}
        value={baseScheme}
        role="radiogroup"
        ariaLabel={editorCopy.baseSchemeLabel}
        slotName="custom-theme-base-scheme"
        accent={baseScheme === 'light' ? 'amber' : 'cyan'}
        trackClass="gap-1.5 p-1"
        itemClass="flex items-center justify-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium"
        onChange={(next) => (baseScheme = next)}
      >
        {#snippet item({ item: entry, active })}
          {#if entry.id === 'dark'}
            <Moon class={`h-3.5 w-3.5 ${active ? 'text-accent-cyan' : 'text-studio-muted'}`} />
            <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
              {m.settings.themes.darkSchemeLabel}
            </span>
          {:else}
            <Sun class={`h-3.5 w-3.5 ${active ? 'text-accent-amber' : 'text-studio-muted'}`} />
            <span class={active ? 'text-accent-amber' : 'text-studio-muted'}>
              {m.settings.themes.lightSchemeLabel}
            </span>
          {/if}
        {/snippet}
      </LiquidGlassSegment>
    </div>
  </div>

  <div class="flex flex-wrap items-center gap-2">
    <span class="text-[11px] text-studio-muted">{editorCopy.cloneFromLabel}:</span>
    <button
      type="button"
      onclick={() => cloneBuiltin('starlight-monitor')}
      class="rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] text-studio-ink hover:bg-studio-elevated"
    >
      {m.common.theme.items['starlight-monitor'].label}
    </button>
    <button
      type="button"
      onclick={() => cloneBuiltin('sakura-sky')}
      class="rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] text-studio-ink hover:bg-studio-elevated"
    >
      {m.common.theme.items['sakura-sky'].label}
    </button>
    {#if themeStore.overdriveUnlocked}
      <button
        type="button"
        onclick={() => cloneBuiltin('vdsf-overdrive')}
        class="rounded-lg border border-studio-border bg-studio-surface px-2.5 py-1 text-[11px] text-studio-ink hover:bg-studio-elevated"
      >
        {m.common.theme.items['vdsf-overdrive'].label}
      </button>
    {/if}
  </div>

  <div class="space-y-2">
    <span class="block text-xs font-medium text-studio-muted">{editorCopy.tokensLabel}</span>
    <div class="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-5">
      {#each tokenEntries as entry (entry.key)}
        <div
          class={`rounded-xl border p-2.5 ${
            entry.valid
              ? 'border-studio-border-soft bg-studio-surface'
              : 'border-accent-rose/70 bg-accent-rose/10'
          }`}
        >
          <label
            for={`theme-token-${entry.key}`}
            class="mb-1.5 block truncate text-[11px] font-medium text-studio-muted"
          >
            {entry.label}
          </label>
          <div class="flex items-center gap-2">
            <input
              type="color"
              value={entry.valid ? entry.value : '#000000'}
              oninput={(e) => setTokenValue(entry.key, (e.currentTarget as HTMLInputElement).value)}
              aria-label={entry.label}
              class="h-7 w-7 shrink-0 cursor-pointer rounded-md border border-studio-border bg-transparent p-0"
            />
            <input
              id={`theme-token-${entry.key}`}
              type="text"
              maxlength="7"
              value={entry.value}
              oninput={(e) => setTokenValue(entry.key, (e.currentTarget as HTMLInputElement).value)}
              class="min-w-0 flex-1 rounded-lg border border-studio-border bg-studio-bg px-2 py-1 font-mono text-[11px] text-studio-ink"
            />
          </div>
        </div>
      {/each}
    </div>
  </div>

  {#if validationError}
    <p
      role="alert"
      class="rounded-xl border border-accent-rose/55 bg-accent-rose/10 px-3 py-2 text-xs text-accent-rose"
    >
      {validationError}
    </p>
  {/if}

  <div class="flex items-center justify-end gap-2 pt-1">
    <button
      type="button"
      onclick={handleCancel}
      class="rounded-xl border border-studio-border bg-studio-surface px-3.5 py-2 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {editorCopy.cancelButton}
    </button>
    <button
      type="button"
      onclick={handleSave}
      class="inline-flex items-center gap-1.5 rounded-xl bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
    >
      <Check class="h-3.5 w-3.5" />
      <span>{editorCopy.saveButton}</span>
    </button>
  </div>
</div>
