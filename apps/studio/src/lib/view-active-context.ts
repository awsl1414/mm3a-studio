import { createContext } from 'svelte';
import { i18nStore } from './i18n/i18n.svelte';
import type { Messages, StudioLocale } from './i18n/types';

export type ViewActiveGetter = () => boolean;

export interface ViewI18nHandle {
  readonly locale: StudioLocale;
  readonly m: Messages;
  formatNumber: (value: number, options?: Intl.NumberFormatOptions) => string;
}

const ALWAYS_ACTIVE: ViewActiveGetter = () => true;

const [getViewActiveContext, setViewActiveContextInternal, hasViewActiveContext] =
  createContext<ViewActiveGetter>();

const [getViewI18nContext, setViewI18nContextInternal, hasViewI18nContext] =
  createContext<ViewI18nHandle>();

export function setViewActiveContext(isActive: ViewActiveGetter): ViewActiveGetter {
  return setViewActiveContextInternal(isActive);
}

/**
 * 读取当前保活视图的激活状态 getter。
 * 在无保活宿主包裹的孤立单测、移动端或独立窗口下安全回退为恒 `true`。
 */
export function useViewActive(): ViewActiveGetter {
  try {
    if (hasViewActiveContext()) {
      return getViewActiveContext();
    }
  } catch {
    // 非组件初始化期调用时回退为可见态，避免孤立调用抛错。
  }
  return ALWAYS_ACTIVE;
}

export function setViewI18nContext(handle: ViewI18nHandle): ViewI18nHandle {
  return setViewI18nContextInternal(handle);
}

/**
 * 读取当前保活视图的激活门控 i18n 句柄：
 * - 在 `KeepAliveViewPanel` 内，隐藏态冻结当前视图文案避免跨页语言切换触发 600+ 隐藏节点同步重排，
 *   切回激活态时通过 `$effect.pre` 在绘制前瞬间对齐最新语言；
 * - 在外围壳层（侧栏/顶栏/托盘/单测）直接回退实时 `i18nStore`。
 */
export function useViewI18n(): ViewI18nHandle {
  try {
    if (hasViewI18nContext()) {
      return getViewI18nContext();
    }
  } catch {
    // 非组件初始化期调用时回退全局实时 i18nStore。
  }
  return i18nStore;
}

/**
 * 创建保活视图激活门控派生包装器：
 * 隐藏态跳过 `compute()`（解除下游响应订阅，0 隐藏 DOM 变更），激活态瞬间重算对齐最新状态。
 */
export function createActiveGate(isActive: ViewActiveGetter): <T>(compute: () => T) => () => T {
  return <T>(compute: () => T): (() => T) => {
    let initialized = false;
    let cached!: T;
    return () => {
      if (!isActive() && initialized) {
        return cached;
      }
      cached = compute();
      initialized = true;
      return cached;
    };
  };
}
