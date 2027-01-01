export interface SegmentMountHooks {
  getTrackEl: () => HTMLDivElement | null;
  isViewActive: () => boolean;
  isInitializedSnap: () => boolean;
  onReducedTransparencyChange: (matches: boolean) => void;
  onWindowBlur: () => void;
  onVisibilityChange: () => void;
  onOutsideInteract: () => void;
  onInitialSync: () => void;
  onResizeChanged: (isViewActive: boolean, initializedSnap: boolean) => void;
  onCleanup: () => void;
}

/** 挂载分段控件所需的媒体查询、全局失焦/可见性/外部点击与尺寸监听，返回幂等卸载函数。 */
export function mountSegmentDomListeners(hooks: SegmentMountHooks): () => void {
  const mqTransparency =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-transparency: reduce)')
      : null;
  hooks.onReducedTransparencyChange(mqTransparency?.matches ?? false);

  const onTransparencyChange = (e: MediaQueryListEvent): void => {
    hooks.onReducedTransparencyChange(e.matches);
  };
  mqTransparency?.addEventListener('change', onTransparencyChange);

  const onWindowBlur = (): void => hooks.onWindowBlur();
  const onWindowOutsideInteract = (event: Event): void => {
    const el = hooks.getTrackEl();
    if (!el || !(event.target instanceof Node) || !el.contains(event.target)) {
      hooks.onOutsideInteract();
    }
  };
  const onVisibilityChange = (): void => hooks.onVisibilityChange();

  if (typeof window !== 'undefined') {
    window.addEventListener('blur', onWindowBlur);
    window.addEventListener('pointerdown', onWindowOutsideInteract, {
      capture: true,
      passive: true,
    });
    window.addEventListener('click', onWindowOutsideInteract, { capture: true, passive: true });
  }
  if (typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', onVisibilityChange);
  }

  hooks.onInitialSync();

  let ro: ResizeObserver | null = null;
  let lastObservedW = 0;
  let lastObservedH = 0;
  const trackEl = hooks.getTrackEl();
  if (typeof ResizeObserver !== 'undefined' && trackEl) {
    ro = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (entry) {
        const w = Math.round(entry.contentRect.width);
        const h = Math.round(entry.contentRect.height);
        // 面板隐藏（0×0）或显隐切换后尺寸未变时跳过，杜绝切页触发全量重测与纹理标脏。
        if (w <= 0 || h <= 0) return;
        if (w === lastObservedW && h === lastObservedH) return;
        lastObservedW = w;
        lastObservedH = h;
      }
      hooks.onResizeChanged(hooks.isViewActive(), hooks.isInitializedSnap());
    });
    ro.observe(trackEl);
  }

  return () => {
    hooks.onCleanup();
    ro?.disconnect();
    mqTransparency?.removeEventListener('change', onTransparencyChange);
    if (typeof window !== 'undefined') {
      window.removeEventListener('blur', onWindowBlur);
      window.removeEventListener('pointerdown', onWindowOutsideInteract, true);
      window.removeEventListener('click', onWindowOutsideInteract, true);
    }
    if (typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', onVisibilityChange);
    }
  };
}
