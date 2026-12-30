/**
 * 为液态玻璃浮层、胶囊与顶栏提供轻量级指针高光坐标与动态掠光倾角更新
 * （按用户显式选择的 `data-motion-style` 与当前材质模式驱动，绝不因 OS reduced-motion 静默降级）。
 */
export function attachGlassPointerSpecular(node: HTMLElement): () => void {
  if (typeof window === 'undefined') {
    return () => undefined;
  }

  let rafId: number | null = null;
  let pendingX = 24;
  let pendingY = 0;
  let pendingAngle = 142;

  const isMotionMinimal = (): boolean =>
    typeof document !== 'undefined' && document.documentElement.dataset.motionStyle === 'minimal';

  const isLiquidActive = (): boolean =>
    typeof document !== 'undefined' && document.documentElement.dataset.glass === 'liquid';

  const commitPosition = (): void => {
    rafId = null;
    node.style.setProperty('--lg-pointer-x', `${pendingX.toFixed(1)}%`);
    node.style.setProperty('--lg-pointer-y', `${pendingY.toFixed(1)}%`);
    node.style.setProperty('--lg-light-angle', `${pendingAngle.toFixed(1)}deg`);
  };

  const handlePointerMove = (event: PointerEvent): void => {
    if (!isLiquidActive() || isMotionMinimal()) return;
    const rect = node.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const ratioX = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
    const ratioY = Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height));
    pendingX = ratioX * 100;
    pendingY = ratioY * 100;
    // 随指针相对中心偏移平滑微旋掠光角度（120deg..168deg）
    pendingAngle = 142 + (ratioX - 0.5) * 32 - (ratioY - 0.5) * 14;
    if (rafId === null) {
      rafId = window.requestAnimationFrame(commitPosition);
    }
  };

  const handlePointerLeave = (): void => {
    if (rafId !== null) {
      window.cancelAnimationFrame(rafId);
      rafId = null;
    }
    node.style.removeProperty('--lg-pointer-x');
    node.style.removeProperty('--lg-pointer-y');
    node.style.removeProperty('--lg-light-angle');
  };

  node.addEventListener('pointermove', handlePointerMove, { passive: true });
  node.addEventListener('pointerleave', handlePointerLeave, { passive: true });

  return () => {
    if (rafId !== null) {
      window.cancelAnimationFrame(rafId);
      rafId = null;
    }
    node.removeEventListener('pointermove', handlePointerMove);
    node.removeEventListener('pointerleave', handlePointerLeave);
  };
}
