/**
 * WAI-ARIA APG roving tabindex 键盘导航索引求解器，供 tablist 与 radiogroup 复用。
 */
export function resolveRovingKeyIndex(
  currentIndex: number,
  key: string,
  count: number,
  isDisabled?: (index: number) => boolean,
): number | null {
  if (count <= 0) {
    return null;
  }

  const disabled = isDisabled ?? (() => false);

  const findEnabledFrom = (start: number, step: 1 | -1): number | null => {
    for (let offset = 0; offset < count; offset++) {
      const idx = (start + offset * step + count * 2) % count;
      if (!disabled(idx)) {
        return idx;
      }
    }
    return null;
  };

  switch (key) {
    case 'ArrowRight':
    case 'ArrowDown':
      return findEnabledFrom(currentIndex + 1, 1);
    case 'ArrowLeft':
    case 'ArrowUp':
      return findEnabledFrom(currentIndex - 1, -1);
    case 'Home':
      return findEnabledFrom(0, 1);
    case 'End':
      return findEnabledFrom(count - 1, -1);
    default:
      return null;
  }
}
