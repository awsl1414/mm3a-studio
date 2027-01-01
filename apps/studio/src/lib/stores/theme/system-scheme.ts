import { normalizeCommandError } from '../../transport';
import { type CustomThemeTokens, isCustomThemeTokens, type ThemeBaseScheme } from '../../types';
import type { LogsStore } from '../logs.svelte';
import { applyCustomCssVarsToRoot, clearCustomCssVarsFromRoot } from './custom-themes';
import { detectSystemColorScheme, SYSTEM_DARK_MEDIA_QUERY, TOKEN_TO_CSS_VAR } from './helpers';

export function syncThemeToDocument(params: {
  theme: string;
  resolvedScheme: ThemeBaseScheme;
  customSource: { scheme: ThemeBaseScheme; tokens: CustomThemeTokens } | null;
  lastAppliedDomSignature: string | null;
  hasInlineCustomCssVars: boolean;
}): {
  changed: boolean;
  lastAppliedDomSignature: string | null;
  hasInlineCustomCssVars: boolean;
} {
  if (typeof document === 'undefined') {
    return {
      changed: false,
      lastAppliedDomSignature: params.lastAppliedDomSignature,
      hasInlineCustomCssVars: params.hasInlineCustomCssVars,
    };
  }
  const root = document.documentElement;
  if (params.customSource && isCustomThemeTokens(params.customSource.tokens)) {
    const { scheme, tokens } = params.customSource;
    const customSig = `${params.theme}|${scheme}|custom:${TOKEN_TO_CSS_VAR.map(([k]) => tokens[k]).join(',')}`;
    if (
      customSig === params.lastAppliedDomSignature &&
      root.dataset.theme === params.theme &&
      root.dataset.scheme === scheme
    ) {
      return {
        changed: false,
        lastAppliedDomSignature: params.lastAppliedDomSignature,
        hasInlineCustomCssVars: params.hasInlineCustomCssVars,
      };
    }
    if (root.dataset.theme !== params.theme) root.dataset.theme = params.theme;
    if (root.dataset.scheme !== scheme) root.dataset.scheme = scheme;
    if (root.classList.contains('dark') === (scheme === 'light'))
      root.classList.toggle('dark', scheme !== 'light');
    if (root.style.colorScheme !== scheme) root.style.colorScheme = scheme;
    applyCustomCssVarsToRoot(root, scheme, tokens);
    return { changed: true, lastAppliedDomSignature: customSig, hasInlineCustomCssVars: true };
  }

  const scheme = params.resolvedScheme;
  const builtinSig = `${params.theme}|${scheme}|builtin`;
  if (
    builtinSig === params.lastAppliedDomSignature &&
    !params.hasInlineCustomCssVars &&
    root.dataset.theme === params.theme &&
    root.dataset.scheme === scheme
  ) {
    return {
      changed: false,
      lastAppliedDomSignature: params.lastAppliedDomSignature,
      hasInlineCustomCssVars: params.hasInlineCustomCssVars,
    };
  }
  if (params.hasInlineCustomCssVars) clearCustomCssVarsFromRoot(root);
  if (root.dataset.theme !== params.theme) root.dataset.theme = params.theme;
  if (root.dataset.scheme !== scheme) root.dataset.scheme = scheme;
  if (root.classList.contains('dark') === (scheme === 'light'))
    root.classList.toggle('dark', scheme !== 'light');
  if (root.style.colorScheme !== scheme) root.style.colorScheme = scheme;
  return { changed: true, lastAppliedDomSignature: builtinSig, hasInlineCustomCssVars: false };
}

export async function queryHostSystemColorScheme(params: {
  getSystemColorScheme?: () => Promise<ThemeBaseScheme>;
  canUseHost: boolean;
  logs: LogsStore;
  isCurrent: () => boolean;
  onAuthoritative: (scheme: ThemeBaseScheme) => void;
  onFallback: (scheme: ThemeBaseScheme) => void;
  getCurrent: () => ThemeBaseScheme;
}): Promise<ThemeBaseScheme> {
  if (!params.canUseHost || !params.getSystemColorScheme) {
    const fallback = detectSystemColorScheme();
    params.onFallback(fallback);
    return fallback;
  }
  try {
    const scheme = await params.getSystemColorScheme();
    if (!params.isCurrent()) return params.getCurrent();
    params.onAuthoritative(scheme);
    return scheme;
  } catch (err) {
    if (!params.isCurrent()) return params.getCurrent();
    params.logs.push(
      'WARN',
      'THEME',
      `getSystemColorScheme failed: ${normalizeCommandError(err).message}`,
    );
    const fallback = detectSystemColorScheme();
    params.onFallback(fallback);
    return fallback;
  }
}

export function attachMediaSchemeListener(onChange: () => void): (() => void) | null {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return null;
  }
  const darkMedia = window.matchMedia(SYSTEM_DARK_MEDIA_QUERY);
  if (typeof darkMedia.addEventListener !== 'function') {
    return null;
  }
  darkMedia.addEventListener('change', onChange);
  return () => darkMedia.removeEventListener('change', onChange);
}
