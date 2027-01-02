import { untrack } from 'svelte';
import { scheduleFastDom } from './site-motion';

const SCROLL_KEYS = new Set(['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' ']);

export interface ScrollSpyOptions {
  sectionIds: readonly string[];
  initialActive?: string;
  fallbackFirst?: boolean;
  rescanWhenIncomplete?: boolean;
  probeRatio?: number;
  probeMaxOffset?: number;
}

/**
 * 顶栏锚点 Scroll-Spy 与阅读进度条共享状态机：
 * 点击顶栏锚点后锁定至 scrollend（含 180ms 空闲防抖与 2.2s 硬上限），用户主动滚动立即解锁，
 * 避免长距离平滑滚动途经段落来回折返；进度条单 rAF 仅写 GPU scaleX。
 */
export class ScrollSpyController {
  active = $state<string>('');

  private readonly sectionIds: readonly string[];
  private readonly fallbackFirst: boolean;
  private readonly rescanWhenIncomplete: boolean;
  private readonly probeRatio: number;
  private readonly probeMaxOffset: number;

  private isLocked = false;
  private idleTimer = 0;
  private capTimer = 0;
  private syncScrollNow: (() => void) | null = null;

  constructor(options: ScrollSpyOptions) {
    this.sectionIds = options.sectionIds;
    this.active = options.initialActive ?? '';
    this.fallbackFirst = options.fallbackFirst ?? false;
    this.rescanWhenIncomplete = options.rescanWhenIncomplete ?? false;
    this.probeRatio = options.probeRatio ?? 0.34;
    this.probeMaxOffset = options.probeMaxOffset ?? 260;
  }

  private clearTimers() {
    if (typeof window === 'undefined') {
      this.idleTimer = 0;
      this.capTimer = 0;
      return;
    }
    if (this.idleTimer !== 0) {
      window.clearTimeout(this.idleTimer);
      this.idleTimer = 0;
    }
    if (this.capTimer !== 0) {
      window.clearTimeout(this.capTimer);
      this.capTimer = 0;
    }
  }

  private unlock(resync = false) {
    if (!this.isLocked && this.idleTimer === 0 && this.capTimer === 0) {
      return;
    }
    this.isLocked = false;
    this.clearTimers();
    if (resync && this.syncScrollNow) {
      this.syncScrollNow();
    }
  }

  private scheduleIdleUnlock() {
    if (typeof window === 'undefined') {
      return;
    }
    if (this.idleTimer !== 0) {
      window.clearTimeout(this.idleTimer);
    }
    this.idleTimer = window.setTimeout(() => {
      this.idleTimer = 0;
      this.unlock(true);
    }, 180);
  }

  lock(nextHref: string) {
    this.active = nextHref;
    this.isLocked = true;
    this.clearTimers();
    if (typeof window !== 'undefined') {
      this.scheduleIdleUnlock();
      this.capTimer = window.setTimeout(() => {
        this.capTimer = 0;
        this.unlock(true);
      }, 2200);
    }
  }

  attach(headerEl: HTMLElement | null, scrollProgressEl: HTMLElement | null): () => void {
    if (typeof window === 'undefined') {
      return () => {};
    }

    let sectionTops: Array<{ href: string; top: number }> = [];
    let maxScroll = 1;
    let rafId = 0;

    const measureGeometry = () => {
      const scrollY = window.scrollY;
      maxScroll = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
      sectionTops = this.sectionIds
        .map((id) => {
          const el = document.getElementById(id);
          if (!el) return null;
          return { href: `#${id}`, top: el.getBoundingClientRect().top + scrollY };
        })
        .filter((item): item is { href: string; top: number } => item !== null);
    };

    const syncScrollState = () => {
      rafId = 0;
      if (this.rescanWhenIncomplete && sectionTops.length < this.sectionIds.length) {
        measureGeometry();
      }
      const y = window.scrollY;
      const progress = Math.max(0, Math.min(1, y / maxScroll));
      if (scrollProgressEl) {
        scrollProgressEl.style.transform = `scaleX(${progress.toFixed(4)})`;
      }

      if (this.isLocked || sectionTops.length === 0) {
        return;
      }

      if (y + window.innerHeight >= document.documentElement.scrollHeight - 40) {
        this.active = sectionTops[sectionTops.length - 1].href;
        return;
      }

      const headerH = headerEl?.offsetHeight ?? 64;
      const probeOffset =
        headerH +
        Math.min(
          this.probeMaxOffset,
          Math.max(120, Math.round((window.innerHeight - headerH) * this.probeRatio)),
        );
      const probeY = y + probeOffset;
      let current = this.fallbackFirst ? sectionTops[0].href : '';
      for (const sec of sectionTops) {
        if (probeY >= sec.top) {
          current = sec.href;
        }
      }
      if (current !== this.active) {
        this.active = current;
      }
    };

    const onScroll = () => {
      if (this.isLocked) {
        this.scheduleIdleUnlock();
      }
      if (rafId === 0) {
        rafId = window.requestAnimationFrame(syncScrollState);
      }
    };

    const onScrollEnd = () => {
      if (this.isLocked) {
        this.unlock(true);
      }
    };

    const onUserScrollIntent = () => {
      if (this.isLocked) {
        this.unlock(false);
      }
    };

    const onPointerDown = (event: PointerEvent) => {
      if (!this.isLocked) {
        return;
      }
      if (event.target instanceof Node && headerEl?.contains(event.target)) {
        return;
      }
      this.unlock(false);
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (!this.isLocked || !SCROLL_KEYS.has(event.key)) {
        return;
      }
      if (
        event.key === ' ' &&
        event.target instanceof HTMLElement &&
        event.target.closest('a, button, input, textarea, select')
      ) {
        return;
      }
      this.unlock(false);
    };

    const onResize = () => {
      measureGeometry();
      onScroll();
    };

    this.syncScrollNow = syncScrollState;
    const cancelInitialMeasure = scheduleFastDom(measureGeometry, () => untrack(syncScrollState));

    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(onResize) : null;
    ro?.observe(document.body);
    ro?.observe(document.documentElement);

    let fontsCancelled = false;
    if ('fonts' in document) {
      void document.fonts.ready.then(() => {
        if (!fontsCancelled) {
          onResize();
        }
      });
    }

    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('scrollend', onScrollEnd, { passive: true });
    window.addEventListener('resize', onResize, { passive: true });
    window.addEventListener('wheel', onUserScrollIntent, { passive: true });
    window.addEventListener('touchmove', onUserScrollIntent, { passive: true });
    window.addEventListener('pointerdown', onPointerDown, { passive: true });
    window.addEventListener('keydown', onKeyDown);

    return () => {
      fontsCancelled = true;
      cancelInitialMeasure();
      this.syncScrollNow = null;
      if (rafId !== 0) {
        window.cancelAnimationFrame(rafId);
      }
      this.isLocked = false;
      this.clearTimers();
      ro?.disconnect();
      window.removeEventListener('scroll', onScroll);
      window.removeEventListener('scrollend', onScrollEnd);
      window.removeEventListener('resize', onResize);
      window.removeEventListener('wheel', onUserScrollIntent);
      window.removeEventListener('touchmove', onUserScrollIntent);
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }
}

export function createScrollSpy(options: ScrollSpyOptions): ScrollSpyController {
  return new ScrollSpyController(options);
}
