import { deriveComplementaryPalette } from '../../constants';
import { normalizeCommandError, type StudioTransport } from '../../transport';
import {
  type ActionNotice,
  type CommunityRegion,
  type CustomThemeDefinition,
  type CustomThemeTokens,
  type CustomThemeVariants,
  isValidHexColor,
  type ThemeBaseScheme,
} from '../../types';
import type { LogsStore } from '../logs.svelte';
import {
  ALL_MANAGED_CSS_VARS,
  type CustomThemeMutationResult,
  cloneCustomThemeVariants,
  KV_KEY_COMMUNITY_DEFAULT_REGION,
  KV_KEY_CUSTOM_THEMES,
  slugifyThemeId,
  TOKEN_TO_CSS_VAR,
  validateDualThemeFields,
  validateTokenObject,
} from './helpers';

export function buildCreatedCustomTheme(
  existing: readonly CustomThemeDefinition[],
  input: { name: string; variants: CustomThemeVariants },
): CustomThemeMutationResult {
  const checked = validateDualThemeFields(input.name, input.variants);
  if (!checked.ok) return checked;
  const existingIds = new Set(existing.map((item) => item.id));
  return {
    ok: true,
    theme: {
      id: slugifyThemeId(checked.cleanName, existingIds),
      name: checked.cleanName,
      variants: checked.cleanVariants,
    },
  };
}

export function buildUpdatedCustomTheme(def: CustomThemeDefinition): CustomThemeMutationResult {
  const checked = validateDualThemeFields(def.name, def.variants);
  if (!checked.ok) return checked;
  return {
    ok: true,
    theme: { id: def.id, name: checked.cleanName, variants: checked.cleanVariants },
  };
}

export function serializeExportedCustomTheme(target: CustomThemeDefinition): string {
  return JSON.stringify(
    {
      schemaVersion: '2.0.0',
      id: target.id,
      name: target.name,
      variants: cloneCustomThemeVariants(target.variants),
    },
    null,
    2,
  );
}

export function parseImportedCustomThemeJson(
  rawJson: string,
  existing: readonly CustomThemeDefinition[],
): CustomThemeMutationResult {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch {
    return { ok: false, errorCode: 'invalid_json' };
  }
  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
    return { ok: false, errorCode: 'invalid_json' };
  }
  const obj = parsed as Record<string, unknown>;
  const rawName = typeof obj.name === 'string' ? obj.name : '';

  let variantsCandidate: unknown;
  if (obj.variants !== undefined) {
    variantsCandidate = obj.variants;
  } else if (obj.tokens !== undefined) {
    if (obj.baseScheme !== 'light' && obj.baseScheme !== 'dark') {
      return { ok: false, errorCode: 'invalid_base_scheme' };
    }
    const singleCheck = validateTokenObject(obj.tokens, 'tokens');
    if (!singleCheck.ok) return singleCheck;
    variantsCandidate =
      obj.baseScheme === 'light'
        ? {
            light: singleCheck.cleanTokens,
            dark: deriveComplementaryPalette(singleCheck.cleanTokens, 'dark'),
          }
        : {
            light: deriveComplementaryPalette(singleCheck.cleanTokens, 'light'),
            dark: singleCheck.cleanTokens,
          };
  } else {
    return { ok: false, errorCode: 'invalid_token', invalidField: 'variants' };
  }

  const checked = validateDualThemeFields(rawName, variantsCandidate);
  if (!checked.ok) return checked;

  const existingIds = new Set(existing.map((item) => item.id));
  const id =
    typeof obj.id === 'string' &&
    /^custom-[a-z0-9][a-z0-9_-]{0,55}$/.test(obj.id) &&
    !existingIds.has(obj.id)
      ? obj.id
      : slugifyThemeId(checked.cleanName, existingIds);

  return { ok: true, theme: { id, name: checked.cleanName, variants: checked.cleanVariants } };
}

export function applyCustomCssVarsToRoot(
  root: HTMLElement,
  scheme: ThemeBaseScheme,
  tokens: CustomThemeTokens,
): void {
  const isLight = scheme === 'light';
  for (const [key, cssVar] of TOKEN_TO_CSS_VAR) {
    const color = tokens[key];
    if (isValidHexColor(color)) root.style.setProperty(cssVar, color);
  }
  root.style.setProperty('--color-studio-border-soft', tokens.border);
  root.style.setProperty('--color-studio-subtle', tokens.muted);
  root.style.setProperty(
    '--color-studio-disabled',
    isLight
      ? `color-mix(in oklab, ${tokens.muted} 88%, ${tokens.panel})`
      : `color-mix(in oklab, ${tokens.muted} 82%, ${tokens.panel})`,
  );
  root.style.setProperty('--color-studio-on-accent', isLight ? '#ffffff' : '#0b0c10');
}

export function clearCustomCssVarsFromRoot(root: HTMLElement): void {
  for (const cssVar of ALL_MANAGED_CSS_VARS) {
    root.style.removeProperty(cssVar);
  }
}

export function persistCustomThemesEntry(
  transport: StudioTransport | null,
  themes: readonly CustomThemeDefinition[],
  logs: LogsStore,
): void {
  if (!transport?.storageSetKvEntry) return;
  void transport
    .storageSetKvEntry(
      KV_KEY_CUSTOM_THEMES,
      'theme',
      themes.map((item) => ({
        ...item,
        variants: cloneCustomThemeVariants(item.variants),
      })),
    )
    .catch((err) => {
      logs.push(
        'WARN',
        'THEME',
        `storageSetKvEntry(custom_themes) failed: ${normalizeCommandError(err).message}`,
      );
    });
}

export function persistCommunityRegionEntry(
  transport: StudioTransport | null,
  region: CommunityRegion,
  logs: LogsStore,
): void {
  void transport
    ?.storageSetKvEntry?.(KV_KEY_COMMUNITY_DEFAULT_REGION, 'community', region)
    .catch((err) => {
      logs.push(
        'WARN',
        'THEME',
        `storageSetKvEntry(community.default_region) failed: ${normalizeCommandError(err).message}`,
      );
    });
}

export interface CustomThemeOpsHost {
  getCustomThemes: () => CustomThemeDefinition[];
  getActiveThemeId: () => string;
  getBaseTheme: () => string;
  commit: (
    nextThemes: CustomThemeDefinition[],
    notice: ActionNotice,
    nextActiveId?: string,
  ) => void;
  onNotice?: (notice: ActionNotice) => void;
}

export function createCustomThemeOp(
  host: CustomThemeOpsHost,
  input: { name: string; variants: CustomThemeVariants },
): CustomThemeMutationResult {
  const existing = host.getCustomThemes();
  const result = buildCreatedCustomTheme(existing, input);
  if (!result.ok) return result;
  host.commit(
    [...existing, result.theme],
    { kind: 'custom_theme_saved', name: result.theme.name },
    result.theme.id,
  );
  return result;
}

export function updateCustomThemeOp(
  host: CustomThemeOpsHost,
  def: CustomThemeDefinition,
): CustomThemeMutationResult {
  const existing = host.getCustomThemes();
  const idx = existing.findIndex((item) => item.id === def.id);
  if (idx < 0) return createCustomThemeOp(host, { name: def.name, variants: def.variants });
  const result = buildUpdatedCustomTheme(def);
  if (!result.ok) return result;
  host.commit(
    existing.map((item, i) => (i === idx ? result.theme : item)),
    { kind: 'custom_theme_saved', name: result.theme.name },
  );
  return result;
}

export function deleteCustomThemeOp(host: CustomThemeOpsHost, id: string): boolean {
  const existing = host.getCustomThemes();
  const target = existing.find((item) => item.id === id);
  if (!target) return false;
  host.commit(
    existing.filter((item) => item.id !== id),
    { kind: 'custom_theme_deleted', name: target.name },
    host.getActiveThemeId() === id ? host.getBaseTheme() : undefined,
  );
  return true;
}

export function exportCustomThemeOp(host: CustomThemeOpsHost, id: string): string | null {
  const target = host.getCustomThemes().find((item) => item.id === id);
  if (!target) return null;
  host.onNotice?.({ kind: 'custom_theme_exported', name: target.name });
  return serializeExportedCustomTheme(target);
}

export function importCustomThemeOp(
  host: CustomThemeOpsHost,
  rawJson: string,
): CustomThemeMutationResult {
  const existing = host.getCustomThemes();
  const result = parseImportedCustomThemeJson(rawJson, existing);
  if (!result.ok) return result;
  host.commit(
    [...existing, result.theme],
    { kind: 'custom_theme_imported', name: result.theme.name },
    result.theme.id,
  );
  return result;
}
