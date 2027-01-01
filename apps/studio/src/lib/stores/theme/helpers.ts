import { COMMUNITY_REGIONS, deriveComplementaryPalette } from '../../constants';
import {
  type CommunityRegion,
  type CustomThemeDefinition,
  type CustomThemeTokens,
  type CustomThemeVariants,
  isCustomThemeDefinition,
  isCustomThemeTokens,
  isValidHexColor,
  type NotificationPreferencesDto,
  type StudioThemeId,
  type ThemeBaseScheme,
  type VisualPreferencesDto,
} from '../../types';

export const KV_KEY_COMMUNITY_DEFAULT_REGION = 'community.default_region';
export const KV_KEY_CUSTOM_THEMES = 'theme.custom_themes';
export const ASSISTANT_AVATAR_BLOB_ID = 'assistant-avatar';

export const TOKEN_TO_CSS_VAR: ReadonlyArray<readonly [keyof CustomThemeTokens, string]> = [
  ['bg', '--color-studio-bg'],
  ['surface', '--color-studio-surface'],
  ['panel', '--color-studio-panel'],
  ['elevated', '--color-studio-elevated'],
  ['border', '--color-studio-border'],
  ['ink', '--color-studio-ink'],
  ['muted', '--color-studio-muted'],
  ['accentCyan', '--color-accent-cyan'],
  ['accentRose', '--color-accent-rose'],
  ['accentAmber', '--color-accent-amber'],
];

export const DERIVED_CSS_VARS = [
  '--color-studio-border-soft',
  '--color-studio-subtle',
  '--color-studio-disabled',
  '--color-studio-on-accent',
] as const;

export const SYSTEM_DARK_MEDIA_QUERY = '(prefers-color-scheme: dark)';
export const SYSTEM_LIGHT_MEDIA_QUERY = '(prefers-color-scheme: light)';

export const ALL_MANAGED_CSS_VARS = [
  ...TOKEN_TO_CSS_VAR.map(([, cssVar]) => cssVar),
  ...DERIVED_CSS_VARS,
] as const;

export type CustomThemeValidationErrorCode =
  'invalid_json' | 'invalid_name' | 'invalid_base_scheme' | 'invalid_token';

export type CustomThemeMutationResult =
  | { ok: true; theme: CustomThemeDefinition }
  | { ok: false; errorCode: CustomThemeValidationErrorCode; invalidField?: string };

export function detectSystemColorScheme(): ThemeBaseScheme {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return 'light';
  }
  const darkMatch = window.matchMedia(SYSTEM_DARK_MEDIA_QUERY);
  const lightMatch = window.matchMedia(SYSTEM_LIGHT_MEDIA_QUERY);
  return darkMatch.matches && !lightMatch.matches ? 'dark' : 'light';
}

export function isValidThemeId(raw: string | null): raw is StudioThemeId {
  return raw === 'starlight-monitor' || raw === 'sakura-sky' || raw === 'vdsf-overdrive';
}

export function isCommunityRegion(raw: string | null): raw is CommunityRegion {
  return raw !== null && (COMMUNITY_REGIONS as readonly string[]).includes(raw);
}

export function normalizeTokensLower(tokens: CustomThemeTokens): CustomThemeTokens {
  return {
    bg: tokens.bg.toLowerCase(),
    surface: tokens.surface.toLowerCase(),
    panel: tokens.panel.toLowerCase(),
    elevated: tokens.elevated.toLowerCase(),
    border: tokens.border.toLowerCase(),
    ink: tokens.ink.toLowerCase(),
    muted: tokens.muted.toLowerCase(),
    accentCyan: tokens.accentCyan.toLowerCase(),
    accentRose: tokens.accentRose.toLowerCase(),
    accentAmber: tokens.accentAmber.toLowerCase(),
  };
}

export function cloneCustomThemeVariants(variants: CustomThemeVariants): CustomThemeVariants {
  return {
    light: { ...variants.light },
    dark: { ...variants.dark },
  };
}

export function normalizeStoredCustomTheme(raw: unknown): CustomThemeDefinition | null {
  if (isCustomThemeDefinition(raw)) {
    return {
      id: raw.id,
      name: raw.name,
      variants: {
        light: normalizeTokensLower(raw.variants.light),
        dark: normalizeTokensLower(raw.variants.dark),
      },
    };
  }
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return null;
  const obj = raw as Record<string, unknown>;
  if (
    typeof obj.id !== 'string' ||
    !/^[a-z0-9][a-z0-9_-]{0,63}$/.test(obj.id) ||
    isValidThemeId(obj.id)
  ) {
    return null;
  }
  const cleanName = typeof obj.name === 'string' ? obj.name.trim() : '';
  if (cleanName.length < 1 || cleanName.length > 32) return null;
  if (
    (obj.baseScheme === 'light' || obj.baseScheme === 'dark') &&
    isCustomThemeTokens(obj.tokens)
  ) {
    const clean = normalizeTokensLower(obj.tokens);
    const variants: CustomThemeVariants =
      obj.baseScheme === 'light'
        ? { light: clean, dark: deriveComplementaryPalette(clean, 'dark') }
        : { light: deriveComplementaryPalette(clean, 'light'), dark: clean };
    return { id: obj.id, name: cleanName, variants };
  }
  return null;
}

export function slugifyThemeId(name: string, existingIds: ReadonlySet<string>): string {
  const ascii = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 28);
  const base = `custom-${ascii || 'palette'}`;
  if (!existingIds.has(base)) return base;
  let idx = 2;
  while (existingIds.has(`${base}-${idx}`)) idx += 1;
  return `${base}-${idx}`;
}

export function validateTokenObject(
  tokens: unknown,
  prefix: string,
):
  | { ok: true; cleanTokens: CustomThemeTokens }
  | { ok: false; errorCode: CustomThemeValidationErrorCode; invalidField?: string } {
  if (typeof tokens !== 'object' || tokens === null || Array.isArray(tokens)) {
    return { ok: false, errorCode: 'invalid_token', invalidField: prefix };
  }
  const record = tokens as Record<string, unknown>;
  for (const [key] of TOKEN_TO_CSS_VAR) {
    if (!isValidHexColor(record[key])) {
      return { ok: false, errorCode: 'invalid_token', invalidField: key };
    }
  }
  if (!isCustomThemeTokens(tokens)) {
    return { ok: false, errorCode: 'invalid_token', invalidField: prefix };
  }
  return { ok: true, cleanTokens: normalizeTokensLower(tokens) };
}

export function validateDualThemeFields(
  name: string,
  variants: unknown,
):
  | { ok: true; cleanName: string; cleanVariants: CustomThemeVariants }
  | { ok: false; errorCode: CustomThemeValidationErrorCode; invalidField?: string } {
  const cleanName = typeof name === 'string' ? name.trim() : '';
  if (cleanName.length < 1 || cleanName.length > 32) {
    return { ok: false, errorCode: 'invalid_name' };
  }
  if (typeof variants !== 'object' || variants === null || Array.isArray(variants)) {
    return { ok: false, errorCode: 'invalid_token', invalidField: 'variants' };
  }
  const rec = variants as Record<string, unknown>;
  const lightCheck = validateTokenObject(rec.light, 'light');
  if (!lightCheck.ok) return lightCheck;
  const darkCheck = validateTokenObject(rec.dark, 'dark');
  if (!darkCheck.ok) return darkCheck;
  return {
    ok: true,
    cleanName,
    cleanVariants: { light: lightCheck.cleanTokens, dark: darkCheck.cleanTokens },
  };
}

export function formatLocalDateKey(now: Date): string {
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
}

export function cloneNotificationPrefs(
  prefs: NotificationPreferencesDto,
): NotificationPreferencesDto {
  return {
    enabled: prefs.enabled,
    categories: { ...prefs.categories },
    trayMinimizeHintShown: prefs.trayMinimizeHintShown,
    lastGreetingNoticeKey: prefs.lastGreetingNoticeKey ?? null,
  };
}

export function notificationsEqual(
  a: NotificationPreferencesDto,
  b: NotificationPreferencesDto,
): boolean {
  return (
    a.enabled === b.enabled &&
    a.trayMinimizeHintShown === b.trayMinimizeHintShown &&
    (a.lastGreetingNoticeKey ?? null) === (b.lastGreetingNoticeKey ?? null) &&
    a.categories.deviceEvents === b.categories.deviceEvents &&
    a.categories.otaEvents === b.categories.otaEvents &&
    a.categories.automationAndPower === b.categories.automationAndPower &&
    a.categories.careGreetings === b.categories.careGreetings &&
    a.categories.trayHints === b.categories.trayHints
  );
}

function customThemeTokensEqual(a: CustomThemeTokens, b: CustomThemeTokens): boolean {
  const keysA = Object.keys(a) as Array<keyof CustomThemeTokens>;
  if (keysA.length !== Object.keys(b).length) return false;
  for (const key of keysA) {
    if (a[key] !== b[key]) return false;
  }
  return true;
}

export function customThemesEqual(
  a: readonly CustomThemeDefinition[],
  b: readonly CustomThemeDefinition[],
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    const ta = a[i];
    const tb = b[i];
    if (
      ta.id !== tb.id ||
      ta.name !== tb.name ||
      !customThemeTokensEqual(ta.variants.light, tb.variants.light) ||
      !customThemeTokensEqual(ta.variants.dark, tb.variants.dark)
    ) {
      return false;
    }
  }
  return true;
}

export function serializePreferencesSignature(prefs: VisualPreferencesDto): string {
  const n = prefs.notifications;
  const u = prefs.appUpdate;
  const customSig = (prefs.customThemes ?? [])
    .map(
      (t) =>
        `${t.id}:${t.name}:${Object.values(t.variants.light).join(',')}:${Object.values(t.variants.dark).join(',')}`,
    )
    .join(';');
  return [
    prefs.theme,
    prefs.appearanceMode ?? '',
    prefs.locale,
    prefs.activeThemeId ?? '',
    prefs.overdriveUnlocked ? '1' : '0',
    prefs.pureMonitorMode ? '1' : '0',
    prefs.minimizeToTray ? '1' : '0',
    prefs.launchAtLogin ? '1' : '0',
    prefs.autoReconnectOnWake ? '1' : '0',
    prefs.popoverPinned ? '1' : '0',
    prefs.popoverAutoHideOnBlur ? '1' : '0',
    prefs.ambientEffect ?? '',
    prefs.ambientEffectIntensity ?? '',
    prefs.festiveEasterEggsEnabled ? '1' : '0',
    prefs.glassMode ?? '',
    prefs.glassIntensity ?? '',
    n
      ? `${n.enabled ? 1 : 0}${n.trayMinimizeHintShown ? 1 : 0}:${n.lastGreetingNoticeKey ?? ''}:${n.categories.deviceEvents ? 1 : 0}${n.categories.otaEvents ? 1 : 0}${n.categories.automationAndPower ? 1 : 0}${n.categories.careGreetings ? 1 : 0}${n.categories.trayHints ? 1 : 0}`
      : '',
    u
      ? `${u.autoCheckOnStartup ? 1 : 0}${u.includePrereleases ? 1 : 0}:${u.skippedVersion ?? ''}`
      : '',
    customSig,
  ].join('|');
}
