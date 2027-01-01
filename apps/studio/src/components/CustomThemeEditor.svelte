<script lang="ts">
import { Check, Moon, Sparkles, Sun } from '@lucide/svelte';
import { onDestroy } from 'svelte';
import {
  BUILTIN_THEME_PALETTES,
  CUSTOM_THEME_TOKEN_KEYS,
  DEFAULT_THEME_ID,
  deriveComplementaryPalette,
} from '../lib/constants';
import { i18nStore, themeStore } from '../lib/stores';
import {
  type CustomThemeDefinition,
  type CustomThemeTokens,
  type CustomThemeVariants,
  isCustomThemeTokens,
  isValidHexColor,
  type StudioThemeId,
  type ThemeBaseScheme,
} from '../lib/types';
import { LiquidGlassSegment } from './ui';

const VARIANT_ITEMS: ReadonlyArray<{ id: ThemeBaseScheme }> = [{ id: 'light' }, { id: 'dark' }];

interface Props {
  editingTheme: CustomThemeDefinition | null;
  onSaved: () => void;
  onCancel: () => void;
}

let { editingTheme, onSaved, onCancel }: Props = $props();

let name = $state('');
let editingScheme = $state<ThemeBaseScheme>('light');
let variants = $state<CustomThemeVariants>({
  light: { ...BUILTIN_THEME_PALETTES[DEFAULT_THEME_ID].light },
  dark: { ...BUILTIN_THEME_PALETTES[DEFAULT_THEME_ID].dark },
});
let validationError = $state<string | null>(null);
let initializedForId = $state<string | null | undefined>(undefined);

$effect(() => {
  const targetKey = editingTheme?.id ?? null;
  if (initializedForId === targetKey) return;
  initializedForId = targetKey;
  editingScheme = themeStore.resolvedScheme;
  if (editingTheme) {
    name = editingTheme.name;
    variants = {
      light: { ...editingTheme.variants.light },
      dark: { ...editingTheme.variants.dark },
    };
  } else {
    const activeCustom = themeStore.activeCustomTheme;
    name = '';
    if (activeCustom) {
      variants = {
        light: { ...activeCustom.variants.light },
        dark: { ...activeCustom.variants.dark },
      };
    } else {
      const builtin = BUILTIN_THEME_PALETTES[themeStore.theme];
      variants = {
        light: { ...builtin.light },
        dark: { ...builtin.dark },
      };
    }
  }
  validationError = null;
});

let m = $derived(i18nStore.m);
let editorCopy = $derived(m.settings.themes.editor);
let activeTokens = $derived(variants[editingScheme]);
let tokenEntries = $derived(
  CUSTOM_THEME_TOKEN_KEYS.map((key) => {
    const value = activeTokens[key];
    return {
      key,
      label: editorCopy.tokenNames[key],
      value,
      valid: isValidHexColor(value),
    };
  }),
);

function syncLivePreview(): void {
  const current = variants[editingScheme];
  if (isCustomThemeTokens(current)) {
    themeStore.previewCustomTheme(editingScheme, current);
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
  variants = {
    light: { ...palette.light },
    dark: { ...palette.dark },
  };
  validationError = null;
}

function deriveOppositeVariant(): void {
  const sourceScheme: ThemeBaseScheme = editingScheme === 'light' ? 'dark' : 'light';
  const source = variants[sourceScheme];
  if (!isCustomThemeTokens(source)) return;
  variants = {
    ...variants,
    [editingScheme]: deriveComplementaryPalette(source, editingScheme),
  };
  validationError = null;
}

function setTokenValue(key: keyof CustomThemeTokens, value: string): void {
  variants = {
    ...variants,
    [editingScheme]: {
      ...variants[editingScheme],
      [key]: value,
    },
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
        variants,
      })
    : themeStore.createCustomTheme({
        name,
        variants,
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

<div class="max-h-[65vh] space-y-4 overflow-x-hidden overflow-y-auto pr-1">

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
        class="w-full rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-surface px-3 py-2 text-xs text-studio-ink placeholder:text-studio-subtle"
      />
    </div>

    <div>
      <span class="mb-1 block text-xs font-medium text-studio-muted">
        {editorCopy.variantLabel}
      </span>
      <LiquidGlassSegment
        items={VARIANT_ITEMS}
        value={editingScheme}
        role="radiogroup"
        ariaLabel={editorCopy.variantLabel}
        slotName="custom-theme-variant-scheme"
        accent={editingScheme === 'light' ? 'amber' : 'cyan'}
        trackClass="gap-1 rounded-full p-0.5 [--lg-seg-track-radius:9999px] [--lg-seg-thumb-radius:9999px]"
        itemClass="flex items-center justify-center gap-1.5 rounded-full px-3 py-1.5 text-center text-xs font-medium"
        onChange={(next) => (editingScheme = next)}
      >
        {#snippet item({ item: entry, active })}
          {#if entry.id === 'light'}
            <Sun class={`h-3.5 w-3.5 ${active ? 'text-accent-amber' : 'text-studio-muted'}`} />
            <span class={active ? 'text-accent-amber' : 'text-studio-muted'}>
              {editorCopy.lightVariantLabel}
            </span>
          {:else}
            <Moon class={`h-3.5 w-3.5 ${active ? 'text-accent-cyan' : 'text-studio-muted'}`} />
            <span class={active ? 'text-accent-cyan' : 'text-studio-muted'}>
              {editorCopy.darkVariantLabel}
            </span>
          {/if}
        {/snippet}
      </LiquidGlassSegment>
    </div>
  </div>

  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex flex-wrap items-center gap-2">
      <span class="text-[11px] text-studio-muted">{editorCopy.cloneFromLabel}:</span>
      <button
        type="button"
        onclick={() => cloneBuiltin('sakura-sky')}
        class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] text-studio-ink hover:bg-studio-elevated"
      >
        {m.common.theme.items['sakura-sky'].label}
      </button>
      <button
        type="button"
        onclick={() => cloneBuiltin('starlight-monitor')}
        class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] text-studio-ink hover:bg-studio-elevated"
      >
        {m.common.theme.items['starlight-monitor'].label}
      </button>
      {#if themeStore.overdriveUnlocked}
        <button
          type="button"
          onclick={() => cloneBuiltin('vdsf-overdrive')}
          class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-3 py-1 text-[11px] text-studio-ink hover:bg-studio-elevated"
        >
          {m.common.theme.items['vdsf-overdrive'].label}
        </button>
      {/if}
    </div>

    <button
      type="button"
      data-testid="custom-theme-auto-derive-btn"
      onclick={deriveOppositeVariant}
      class="inline-flex items-center gap-1 rounded-full border border-accent-cyan/40 bg-accent-cyan/10 px-3 py-1 text-[11px] font-medium text-accent-cyan hover:bg-accent-cyan/20"
    >
      <Sparkles class="h-3 w-3" />
      <span>
        {editingScheme === 'light'
          ? editorCopy.autoDeriveFromDark
          : editorCopy.autoDeriveFromLight}
      </span>
    </button>
  </div>

  <div class="space-y-2">
    <span class="block text-xs font-medium text-studio-muted">{editorCopy.tokensLabel}</span>
    <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
      {#each tokenEntries as entry (entry.key)}
        <div
          class={`rounded-[var(--studio-radius-inner)] border p-2.5 ${
            entry.valid
              ? 'border-[var(--studio-card-border-soft)] bg-studio-surface'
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
              class="h-7 w-7 shrink-0 cursor-pointer rounded-full border border-[var(--studio-card-border)] bg-transparent p-0"
            />
            <input
              id={`theme-token-${entry.key}`}
              type="text"
              maxlength="7"
              value={entry.value}
              oninput={(e) => setTokenValue(entry.key, (e.currentTarget as HTMLInputElement).value)}
              class="min-w-0 flex-1 rounded-[var(--studio-radius-control)] border border-[var(--studio-card-border)] bg-studio-bg px-2 py-1 font-mono text-[11px] text-studio-ink"
            />
          </div>
        </div>
      {/each}
    </div>
  </div>

  {#if validationError}
    <p
      role="alert"
      class="rounded-[var(--studio-radius-inner)] border border-accent-rose/55 bg-accent-rose/10 px-3 py-2 text-xs text-accent-rose"
    >
      {validationError}
    </p>
  {/if}

  <div class="flex items-center justify-end gap-2 pt-1">
    <button
      type="button"
      onclick={handleCancel}
      class="rounded-full border border-[var(--studio-card-border)] bg-studio-surface px-4 py-2 text-xs font-medium text-studio-muted hover:text-studio-ink"
    >
      {editorCopy.cancelButton}
    </button>
    <button
      type="button"
      onclick={handleSave}
      class="inline-flex items-center gap-1.5 rounded-full bg-accent-amber px-4 py-2 text-xs font-semibold text-studio-on-accent transition-opacity hover:opacity-90"
    >
      <Check class="h-3.5 w-3.5" />
      <span>{editorCopy.saveButton}</span>
    </button>
  </div>
</div>
