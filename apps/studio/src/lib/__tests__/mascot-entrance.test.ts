// @vitest-environment node
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  MIA_DEFERRED_PET_SPRITES,
  MIA_ENTRANCE_SPRITES,
  MIA_PET_SPRITES,
} from '../../components/mascot/persona-sprites';
import {
  isMascotSpriteDecoded,
  preloadCriticalMascotSprites,
  preloadDecodedImage,
  resetMascotSpriteDecodeCache,
  scheduleDoubleRaf,
  scheduleIdleMascotPredecode,
  shouldMascotHibernate,
} from '../mascot-entrance';
import { createInitialPetMachineState, stepPetMachine } from '../mascot-pet-machine';

interface FakeImageInstance {
  src: string;
  decoding: string;
  complete: boolean;
  onload: (() => void) | null;
  onerror: (() => void) | null;
  decode: () => Promise<void>;
}

function createFakeImageController() {
  const created: {
    url: string;
    resolveDecode: () => void;
    rejectDecode: (err: Error) => void;
    img: FakeImageInstance;
  }[] = [];

  const createImage = () => {
    let resolveDecode = () => {};
    let rejectDecode = (_err: Error) => {};
    const decodePromise = new Promise<void>((res, rej) => {
      resolveDecode = res;
      rejectDecode = rej;
    });

    const record = {
      url: '',
      resolveDecode,
      rejectDecode,
      img: null as unknown as FakeImageInstance,
    };

    const img: FakeImageInstance = {
      get src() {
        return record.url;
      },
      set src(val: string) {
        record.url = val;
      },
      decoding: '',
      complete: false,
      onload: null,
      onerror: null,
      decode: () => decodePromise,
    };
    record.img = img;
    created.push(record);
    return img as unknown as HTMLImageElement;
  };

  return { created, createImage };
}

describe('桌宠首次冷启握手、双 rAF 入场、WebP 分级预解码与隐藏休眠', () => {
  beforeEach(() => {
    resetMascotSpriteDecodeCache();
  });

  afterEach(() => {
    vi.useRealTimers();
    resetMascotSpriteDecodeCache();
  });

  it('仅在 Tauri 桌面端隐藏且非返航阶段进入 0% CPU 休眠，浏览器预览与返航动画保持活跃', () => {
    expect(
      shouldMascotHibernate({
        isTauri: true,
        desktopActive: false,
        machineState: 'idle_stand',
      }),
    ).toBe(true);

    expect(
      shouldMascotHibernate({
        isTauri: true,
        desktopActive: true,
        machineState: 'entering_desktop',
      }),
    ).toBe(false);

    // 召回返航期间虽然 desktopActive 已置 false，但窗口仍在飞回主窗，严禁提前掐断返航演出
    expect(
      shouldMascotHibernate({
        isTauri: true,
        desktopActive: false,
        machineState: 'returning_home',
      }),
    ).toBe(false);

    // 浏览器预览环境（几何检查与 E2E）始终可见不休眠
    expect(
      shouldMascotHibernate({
        isTauri: false,
        desktopActive: false,
        machineState: 'idle_stand',
      }),
    ).toBe(false);

    // 收到 docked_home 阶段后状态机自动退出 returning_home，立即满足休眠条件
    const ctx = {
      connected: true,
      muted: false,
      vuLevel: 0,
      audioReactive: true,
      otaPhase: 'idle',
      roamingEnabled: true,
      dockPopoverEnabled: true,
      reducedMotion: false,
      now: new Date(2026, 5, 10, 14, 0),
    };
    const returning = stepPetMachine(
      createInitialPetMachineState(),
      { type: 'return_home', reason: 'user_recall' },
      ctx,
    ).next;
    expect(returning.state).toBe('returning_home');

    const docked = stepPetMachine(
      returning,
      { type: 'transition_phase', phase: 'docked_home', reason: 'user_recall' },
      ctx,
    ).next;
    expect(docked.state).toBe('idle_stand');
    expect(
      shouldMascotHibernate({
        isTauri: true,
        desktopActive: false,
        machineState: docked.state,
      }),
    ).toBe(true);
  });

  it('scheduleDoubleRaf 严格等待两帧后提交，并在首帧或次帧取消时彻底中断不回调', () => {
    const queue = new Map<number, FrameRequestCallback>();
    let seq = 0;
    const raf = (cb: FrameRequestCallback) => {
      const id = ++seq;
      queue.set(id, cb);
      return id;
    };
    const cancelRaf = (id: number) => {
      queue.delete(id);
    };

    const onReady = vi.fn();
    scheduleDoubleRaf(onReady, raf, cancelRaf);
    expect(onReady).not.toHaveBeenCalled();
    expect(queue.size).toBe(1);

    // 第 1 帧：提交起始态，尚不启动入场过渡
    const first = queue.get(1);
    queue.delete(1);
    first?.(16);
    expect(onReady).not.toHaveBeenCalled();
    expect(queue.size).toBe(1);

    // 第 2 帧：触发入场过渡
    const second = queue.get(2);
    queue.delete(2);
    second?.(32);
    expect(onReady).toHaveBeenCalledTimes(1);

    // 在第 1 帧之后、第 2 帧之前取消 -> 绝不触发回调
    const onCancelled = vi.fn();
    const cancel = scheduleDoubleRaf(onCancelled, raf, cancelRaf);
    const frameA = queue.get(3);
    queue.delete(3);
    frameA?.(48);
    expect(queue.has(4)).toBe(true);
    cancel();
    expect(queue.has(4)).toBe(false);
    expect(onCancelled).not.toHaveBeenCalled();
  });

  it('入场关键帧与延迟预解码完整划分 9 张唯一全身 WebP，并发去重且支持超时兜底与隐藏取消', async () => {
    const uniquePetUrls = new Set(Object.values(MIA_PET_SPRITES));
    const combined = new Set([...MIA_ENTRANCE_SPRITES, ...MIA_DEFERRED_PET_SPRITES]);
    expect(MIA_ENTRANCE_SPRITES).toHaveLength(2);
    expect(combined.size).toBe(uniquePetUrls.size);
    for (const url of uniquePetUrls) {
      expect(combined.has(url)).toBe(true);
    }

    // 关键 2 帧并发去重预解码
    const ctrl = createFakeImageController();
    const p = preloadCriticalMascotSprites(
      [MIA_ENTRANCE_SPRITES[0], MIA_ENTRANCE_SPRITES[1], MIA_ENTRANCE_SPRITES[0]],
      { createImage: ctrl.createImage, timeoutMs: 500 },
    );
    expect(ctrl.created).toHaveLength(2);
    expect(ctrl.created[0]?.img.decoding).toBe('async');
    ctrl.created[0]?.resolveDecode();
    ctrl.created[1]?.resolveDecode();
    await p;

    expect(isMascotSpriteDecoded(MIA_ENTRANCE_SPRITES[0])).toBe(true);
    expect(isMascotSpriteDecoded(MIA_ENTRANCE_SPRITES[1])).toBe(true);

    // 二次预解码直接命中缓存，不再新建 Image 实例
    await preloadCriticalMascotSprites(MIA_ENTRANCE_SPRITES, { createImage: ctrl.createImage });
    expect(ctrl.created).toHaveLength(2);

    // 异常慢资源超过 timeoutMs 时安全收敛，绝不卡死 notify_mascot_ready 握手
    vi.useFakeTimers();
    const slowCtrl = createFakeImageController();
    let slowDone = false;
    const slowPromise = preloadDecodedImage('/slow-sprite.webp', {
      createImage: slowCtrl.createImage,
      timeoutMs: 150,
    }).then(() => {
      slowDone = true;
    });
    await vi.advanceTimersByTimeAsync(160);
    await slowPromise;
    expect(slowDone).toBe(true);
    expect(isMascotSpriteDecoded('/slow-sprite.webp')).toBe(false);

    // 空闲延迟预解码按切片逐张推进，调用取消函数后立即停止后续切片
    const idleCtrl = createFakeImageController();
    const cancelIdle = scheduleIdleMascotPredecode(
      ['/deferred-a.webp', '/deferred-b.webp', '/deferred-c.webp'],
      { createImage: idleCtrl.createImage, delayMs: 80, timeoutMs: 500 },
    );
    expect(idleCtrl.created).toHaveLength(0);

    await vi.advanceTimersByTimeAsync(85);
    expect(idleCtrl.created).toHaveLength(1);
    expect(idleCtrl.created[0]?.url).toBe('/deferred-a.webp');

    // 在首张完成前取消（模拟窗口隐藏休眠），绝不再解码后续图片
    cancelIdle();
    idleCtrl.created[0]?.resolveDecode();
    await vi.advanceTimersByTimeAsync(400);
    expect(idleCtrl.created).toHaveLength(1);
  });
});
