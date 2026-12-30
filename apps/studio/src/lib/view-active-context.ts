import { createContext } from 'svelte';

export type ViewActiveGetter = () => boolean;

const ALWAYS_ACTIVE: ViewActiveGetter = () => true;

const [getViewActiveContext, setViewActiveContextInternal, hasViewActiveContext] =
  createContext<ViewActiveGetter>();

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
