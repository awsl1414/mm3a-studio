import type { zhCN } from './locales/zh-CN';

/**
 * 应用界面显示语言标识（与 Rust `mm3a_core::StudioLocale` 1:1 对齐）。
 * 预留：未来开放日文时追加 `'ja-JP'`。
 */
export type StudioLocale = 'zh-CN' | 'en-US';

export const SUPPORTED_LOCALES: readonly StudioLocale[] = ['zh-CN', 'en-US'];

export const DEFAULT_LOCALE: StudioLocale = 'zh-CN';

export function isStudioLocale(value: unknown): value is StudioLocale {
  return value === 'zh-CN' || value === 'en-US';
}

export type DeepMessageShape<T> = T extends (...args: infer A) => string
  ? (...args: A) => string
  : T extends readonly [string, ...string[]]
    ? { readonly [K in keyof T]: string }
    : T extends readonly string[]
      ? readonly string[]
      : T extends string
        ? string
        : T extends Record<string, unknown>
          ? { readonly [K in keyof T]: DeepMessageShape<T[K]> }
          : T;

export type Messages = DeepMessageShape<typeof zhCN>;
