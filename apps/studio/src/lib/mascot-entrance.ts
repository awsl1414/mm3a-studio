import type { MascotPetStateId } from './mascot-pet-machine';

export type MascotEntranceStage = 'hidden' | 'armed' | 'entering' | 'visible';

export interface MascotHibernateCheck {
  isTauri: boolean;
  desktopActive: boolean;
  machineState: MascotPetStateId;
}

export interface ImageDecodeOptions {
  timeoutMs?: number;
  createImage?: () => HTMLImageElement;
}

export interface IdlePredecodeOptions extends ImageDecodeOptions {
  delayMs?: number;
}

const DEFAULT_CRITICAL_DECODE_TIMEOUT_MS = 400;
const DEFAULT_IDLE_STEP_DELAY_MS = 90;

const decodedUrls = new Set<string>();
const inflightDecodes = new Map<string, Promise<void>>();

/**
 * 判定独立桌面桌宠窗口是否应进入 0% CPU 深度休眠态。
 * 浏览器预览模式（非 Tauri）始终保持活跃；桌面端仅在隐藏且未处于返航演出期间休眠。
 */
export function shouldMascotHibernate(check: MascotHibernateCheck): boolean {
  if (!check.isTauri) {
    return false;
  }
  return !check.desktopActive && check.machineState !== 'returning_home';
}

/**
 * 取消安全版双 `requestAnimationFrame` 调度器：
 * 首帧确保隐藏态起始位姿（`translateY(18px) scale(0.86) opacity: 0`）提交至合成器，
 * 次帧再触发弹性跃出过渡，防止冷启动首帧被浏览器合并跳过。
 */
export function scheduleDoubleRaf(
  onReady: () => void,
  raf: (cb: FrameRequestCallback) => number = (cb) =>
    typeof requestAnimationFrame === 'function'
      ? requestAnimationFrame(cb)
      : (setTimeout(() => cb(Date.now()), 16) as unknown as number),
  cancelRaf: (id: number) => void = (id) => {
    if (typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(id);
    } else {
      clearTimeout(id);
    }
  },
): () => void {
  let cancelled = false;
  let frame1: number | null = null;
  let frame2: number | null = null;

  frame1 = raf(() => {
    frame1 = null;
    if (cancelled) return;
    frame2 = raf(() => {
      frame2 = null;
      if (cancelled) return;
      onReady();
    });
  });

  return () => {
    cancelled = true;
    if (frame1 !== null) {
      cancelRaf(frame1);
      frame1 = null;
    }
    if (frame2 !== null) {
      cancelRaf(frame2);
      frame2 = null;
    }
  };
}

/** 检查目标立绘 URL 是否已完成异步解码缓存。 */
export function isMascotSpriteDecoded(url: string): boolean {
  return decodedUrls.has(url);
}

/** 仅用于测试重置模块级解码缓存。 */
export function resetMascotSpriteDecodeCache(): void {
  decodedUrls.clear();
  inflightDecodes.clear();
}

/**
 * 异步解码单张立绘 WebP（去重 + 限时兜底），确保显窗前像素已就绪且绝不因异常资源阻塞握手。
 */
export function preloadDecodedImage(url: string, options: ImageDecodeOptions = {}): Promise<void> {
  if (!url) {
    return Promise.resolve();
  }
  if (decodedUrls.has(url)) {
    return Promise.resolve();
  }
  const existing = inflightDecodes.get(url);
  if (existing) {
    return existing;
  }
  const factory =
    options.createImage ?? (typeof Image === 'function' ? () => new Image() : undefined);
  if (!factory) {
    decodedUrls.add(url);
    return Promise.resolve();
  }

  const timeoutMs = options.timeoutMs ?? DEFAULT_CRITICAL_DECODE_TIMEOUT_MS;

  const task = new Promise<void>((resolve) => {
    let settled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;

    const finish = (markDecoded: boolean) => {
      if (settled) return;
      settled = true;
      if (timer !== null) {
        clearTimeout(timer);
        timer = null;
      }
      if (markDecoded) {
        decodedUrls.add(url);
      }
      inflightDecodes.delete(url);
      resolve();
    };

    if (timeoutMs > 0) {
      timer = setTimeout(() => finish(false), timeoutMs);
    }

    const img = factory();
    img.decoding = 'async';
    img.onload = () => {
      if (typeof img.decode === 'function') {
        void img
          .decode()
          .then(() => finish(true))
          .catch(() => finish(true));
      } else {
        finish(true);
      }
    };
    img.onerror = () => finish(false);
    img.src = url;

    if (typeof img.decode === 'function') {
      void img
        .decode()
        .then(() => finish(true))
        .catch(() => {
          // 部分引擎在 src 刚赋值时 decode 可能先于 onload 拒绝，交由 onload / onerror / timeout 收敛。
        });
    } else if (img.complete) {
      finish(true);
    }
  });

  inflightDecodes.set(url, task);
  return task;
}

/**
 * 并发预解码入场必需的关键帧（仅当前起跳/待机 1–2 张），不阻塞主线程且不一次性解码全套图集。
 */
export async function preloadCriticalMascotSprites(
  urls: readonly string[],
  options: ImageDecodeOptions = {},
): Promise<void> {
  const unique = [...new Set(urls.filter((u) => typeof u === 'string' && u.length > 0))];
  if (unique.length === 0) return;
  await Promise.all(unique.map((url) => preloadDecodedImage(url, options)));
}

/**
 * 在空闲切片中逐张异步预解码其余姿态立绘，切换姿态时零白闪且不抢占主窗交互帧预算；
 * 返回取消函数，在窗口隐藏或卸载时立即停止后续解码。
 */
export function scheduleIdleMascotPredecode(
  urls: readonly string[],
  options: IdlePredecodeOptions = {},
): () => void {
  const queue = [...new Set(urls.filter((u) => u && !decodedUrls.has(u)))];
  if (queue.length === 0) {
    return () => {};
  }

  let cancelled = false;
  let idleHandle: number | null = null;
  let timerHandle: ReturnType<typeof setTimeout> | null = null;
  const stepDelayMs = options.delayMs ?? DEFAULT_IDLE_STEP_DELAY_MS;

  const scheduleNext = () => {
    if (cancelled || queue.length === 0) return;

    const runOne = () => {
      idleHandle = null;
      timerHandle = null;
      if (cancelled) return;
      const nextUrl = queue.shift();
      if (!nextUrl) return;
      void preloadDecodedImage(nextUrl, {
        timeoutMs: options.timeoutMs ?? 1_200,
        createImage: options.createImage,
      }).finally(() => {
        if (!cancelled && queue.length > 0) {
          scheduleNext();
        }
      });
    };

    const ric =
      typeof window !== 'undefined' &&
      typeof (window as Window & { requestIdleCallback?: unknown }).requestIdleCallback ===
        'function'
        ? (
            window as Window & {
              requestIdleCallback: (cb: () => void, opts?: { timeout: number }) => number;
            }
          ).requestIdleCallback
        : null;

    if (ric) {
      idleHandle = ric(runOne, { timeout: 600 });
    } else {
      timerHandle = setTimeout(runOne, stepDelayMs);
    }
  };

  scheduleNext();

  return () => {
    cancelled = true;
    if (
      idleHandle !== null &&
      typeof window !== 'undefined' &&
      typeof (window as Window & { cancelIdleCallback?: (id: number) => void })
        .cancelIdleCallback === 'function'
    ) {
      (window as Window & { cancelIdleCallback: (id: number) => void }).cancelIdleCallback(
        idleHandle,
      );
      idleHandle = null;
    }
    if (timerHandle !== null) {
      clearTimeout(timerHandle);
      timerHandle = null;
    }
  };
}
