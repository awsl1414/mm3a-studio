import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDisconnectedSnapshot } from '../../lib/constants';
import { deviceStore, motionStore, themeStore } from '../../lib/stores';
import type { StereoVuTelemetry, StudioSnapshotDto } from '../../lib/types';
import { VU_SCALE_KNOTS } from '../../lib/vu-meter-math';
import VuMeter from '../VuMeter.svelte';

interface PaintedSegment {
  x: number;
  y: number;
  fillStyle: string;
  alpha: number;
}

interface PaintedFrame {
  segments: PaintedSegment[];
  texts: string[];
}

function makeOnlineSnapshot(overrides?: Partial<StudioSnapshotDto>): StudioSnapshotDto {
  const base = createDisconnectedSnapshot();
  return {
    ...base,
    revision: 10,
    connected: true,
    firmwareTrack: 'V2Full',
    firmwareVersion: '2.2.0',
    transportMode: 'usb_hid',
    inputSource: 'Usb',
    masterVolume: 50,
    masterVolumeMax: 100,
    muted: false,
    stream: {
      transport: 'USB-C',
      sampleRateHz: 48_000,
      bitDepth: 24,
      codecLabel: 'UAC 1.0 PCM',
      linkLabel: 'USB-C HID',
    },
    ...overrides,
  };
}

function makeVu(left: number, right: number, clipping = false): StereoVuTelemetry {
  return {
    left_peak: left,
    right_peak: right,
    average_peak: (left >> 1) + (right >> 1),
    sample_rate_hz: 48_000,
    clipping,
    bt_state: null,
    bt_codec: null,
    bt_latency_ms: null,
    bt_game_mode: null,
    bt_link_count: null,
    max_peq_bands: 18,
    ext_cap_bits: 3,
  };
}

describe('VuMeter.svelte 真实挂载黑盒行为测试（单段峰值 / 时间衰减 / 真对数刻度 / 扰动清零）', () => {
  let host: HTMLDivElement;
  let instance: ReturnType<typeof mount> | null = null;
  let frames: PaintedFrame[] = [];
  let rafQueue: Map<number, FrameRequestCallback>;
  let nextRafId = 1;
  let fakeNowMs = 1_000;
  let getContextSpy: ReturnType<typeof vi.spyOn>;
  let rafSpy: ReturnType<typeof vi.spyOn>;
  let cancelRafSpy: ReturnType<typeof vi.spyOn>;
  let perfNowSpy: ReturnType<typeof vi.spyOn>;

  function stepAnimationFrames(stepMs: number, count: number): void {
    for (let i = 0; i < count; i++) {
      fakeNowMs += stepMs;
      const pending = Array.from(rafQueue.entries());
      rafQueue.clear();
      for (const [, cb] of pending) {
        cb(fakeNowMs);
      }
      flushSync();
    }
  }

  function lastFrame(): PaintedFrame {
    expect(frames.length).toBeGreaterThan(0);
    return frames[frames.length - 1];
  }

  function rowSegments(frame: PaintedFrame, row: 'left' | 'right'): PaintedSegment[] {
    const ys = Array.from(new Set(frame.segments.map((s) => s.y))).sort((a, b) => a - b);
    expect(ys).toHaveLength(2);
    const targetY = row === 'left' ? ys[0] : ys[1];
    return frame.segments.filter((s) => s.y === targetY).sort((a, b) => a.x - b.x);
  }

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    frames = [];
    rafQueue = new Map();
    nextRafId = 1;
    fakeNowMs = 1_000;

    perfNowSpy = vi.spyOn(performance, 'now').mockImplementation(() => fakeNowMs);
    rafSpy = vi.spyOn(window, 'requestAnimationFrame').mockImplementation((cb) => {
      const id = nextRafId++;
      rafQueue.set(id, cb);
      return id;
    });
    cancelRafSpy = vi.spyOn(window, 'cancelAnimationFrame').mockImplementation((id) => {
      rafQueue.delete(id);
    });

    getContextSpy = vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(() => {
      let currentFrame: PaintedFrame = { segments: [], texts: [] };
      let curX = 0;
      let curY = 0;
      const ctx = {
        fillStyle: '#2e3240',
        globalAlpha: 1,
        font: '',
        textAlign: 'left',
        textBaseline: 'alphabetic',
        save: vi.fn(() => {
          currentFrame = { segments: [], texts: [] };
        }),
        setTransform: vi.fn(),
        clearRect: vi.fn(),
        beginPath: vi.fn(),
        moveTo: vi.fn((x: number, y: number) => {
          curX = x;
          curY = y;
        }),
        arcTo: vi.fn(),
        closePath: vi.fn(),
        fill: vi.fn(() => {
          currentFrame.segments.push({
            x: curX,
            y: curY,
            fillStyle: String(ctx.fillStyle),
            alpha: Number(ctx.globalAlpha),
          });
        }),
        fillText: vi.fn((text: string) => {
          currentFrame.texts.push(String(text));
        }),
        restore: vi.fn(() => {
          frames.push(currentFrame);
        }),
      };
      return ctx as unknown as CanvasRenderingContext2D;
    });

    deviceStore.isPreviewMode = false;
    deviceStore.snapshot = makeOnlineSnapshot();
    deviceStore.vuTelemetry = null;
    motionStore.setReducedMotionOverride(false);
    themeStore.setAppearanceMode('dark');
  });

  afterEach(() => {
    if (instance) {
      unmount(instance);
      instance = null;
    }
    host.remove();
    deviceStore.vuTelemetry = null;
    deviceStore.isPreviewMode = false;
    motionStore.setReducedMotionOverride(false);
    getContextSpy.mockRestore();
    rafSpy.mockRestore();
    cancelRafSpy.mockRestore();
    perfNowSpy.mockRestore();
  });

  it('BUG-1 & BUG-2 回归：峰值严格仅点亮单个离散段，且无新遥测时仍按真实时间驻留并平滑归零停表', () => {
    instance = mount(VuMeter, { target: host });
    flushSync();
    stepAnimationFrames(16, 1);
    const inactiveColor = rowSegments(lastFrame(), 'left')[0].fillStyle;

    // 1. 突发 -2.7 dBFS（raw = 48000，位于 rose 区 segment 20）
    deviceStore.vuTelemetry = makeVu(48_000, 48_000);
    flushSync();
    stepAnimationFrames(16, 1);

    // 2. 随后落到静音附近的低电平（raw = 350 -> -45.4 dBFS，仅点亮 segment 0），之后不再推送任何新遥测！
    deviceStore.vuTelemetry = makeVu(350, 350);
    flushSync();
    // 推进 400 ms（在 700 ms 峰值驻留期内，bar 下跌 ~14.4 dB 至 -17.1 dBFS，严格脱离 segment 18..23）
    stepAnimationFrames(20, 20);
    const midLeft = rowSegments(lastFrame(), 'left');
    expect(midLeft).toHaveLength(24);
    const roseColor = midLeft[20].fillStyle;
    // 在 segment 18..23 区域内，严格只能有 1 个浮空峰值段（index 20）被点亮，绝不会出现 2 个相邻亮块！
    const litHighSegments = midLeft.slice(18).filter((seg) => seg.fillStyle !== inactiveColor);
    expect(litHighSegments).toHaveLength(1);
    expect(litHighSegments[0].fillStyle).toBe(roseColor);

    // 3. 在零新增遥测帧的情况下继续推进 3.2 秒：峰值必须完全衰减汇合到 bar，且 rAF 自动停表（0 空闲开销）
    stepAnimationFrames(20, 160);
    const settledLeft = rowSegments(lastFrame(), 'left');
    const litAfterSettle = settledLeft.slice(1).filter((seg) => seg.fillStyle !== inactiveColor);
    expect(litAfterSettle).toHaveLength(0);
    expect(rafQueue.size).toBe(0);
  });

  it('BUG-3 回归：真对数 dBFS 读数、色区边界与底部刻度比例位置三者严格同源', () => {
    instance = mount(VuMeter, { target: host });
    flushSync();

    // 验证底部刻度 DOM 节点按 VU_SCALE_KNOTS 精确比例定位（非 justify-between 假等距）
    for (const knot of VU_SCALE_KNOTS) {
      const el = host.querySelector<HTMLElement>(`[data-testid="vu-tick-${knot.db}"]`);
      expect(el).not.toBeNull();
      if (knot.db !== -48 && knot.db !== 0) {
        expect(el?.style.left).toBe(`${(knot.normalized * 100).toFixed(4)}%`);
      }
    }

    // 32768 / 65535 = -6.02 dBFS：读数应显示 -6.0 dB，且绝不能点亮 rose 区（segment 20..23）
    deviceStore.vuTelemetry = makeVu(32_768, 200);
    flushSync();
    stepAnimationFrames(16, 1);

    const frame = lastFrame();
    expect(frame.texts[0]).toBe('-6.0 dB');
    // 200 / 65535 = -50.3 dBFS < -48 dBFS：显示 -∞ dB 且全部 24 段灭灯
    expect(frame.texts[1]).toBe('-∞ dB');

    const leftSegs = rowSegments(frame, 'left');
    const rightSegs = rowSegments(frame, 'right');
    const inactiveColor = rightSegs[0].fillStyle;
    // 左声道 -6.0 dB：segment 20..23（-3..0 dB 玫红区）全部未点亮
    for (let i = 20; i < 24; i++) {
      expect(leftSegs[i].fillStyle).toBe(inactiveColor);
    }
    // 右声道 -∞ dB：全部 24 段保持未激活底色
    expect(rightSegs.every((seg) => seg.fillStyle === inactiveColor)).toBe(true);
  });

  it('切源、静音、音量归零、断连时立即清零峰值与削波徽章', () => {
    instance = mount(VuMeter, { target: host });
    flushSync();

    // 触发削波峰值
    deviceStore.vuTelemetry = makeVu(65_535, 65_535, true);
    flushSync();
    stepAnimationFrames(16, 1);
    expect(host.querySelector('[data-testid="vu-meter-clip-badge"]')).not.toBeNull();
    expect(lastFrame().texts[0]).toBe('0.0 dB');

    // 1. 切换输入源（USB -> Bluetooth）且此时遥测暂未变化 -> 立即清除旧源峰值与削波徽章
    deviceStore.vuTelemetry = makeVu(0, 0, false);
    deviceStore.snapshot = makeOnlineSnapshot({ revision: 11, inputSource: 'Bluetooth' });
    flushSync();
    stepAnimationFrames(16, 1);
    expect(host.querySelector('[data-testid="vu-meter-clip-badge"]')).toBeNull();
    expect(lastFrame().texts[0]).toBe('-∞ dB');

    // 2. 再次拉高电平后静音 -> 立即清零
    deviceStore.vuTelemetry = makeVu(50_000, 50_000, false);
    flushSync();
    stepAnimationFrames(16, 1);
    expect(lastFrame().texts[0]).not.toBe('-∞ dB');

    deviceStore.snapshot = makeOnlineSnapshot({
      revision: 12,
      inputSource: 'Bluetooth',
      muted: true,
    });
    flushSync();
    stepAnimationFrames(16, 1);
    expect(lastFrame().texts[0]).toBe('-∞ dB');
    expect(lastFrame().texts[1]).toBe('-∞ dB');

    // 3. 取消静音拉高后把音量归零 -> 立即清零
    deviceStore.snapshot = makeOnlineSnapshot({
      revision: 13,
      inputSource: 'Bluetooth',
      muted: false,
      masterVolume: 40,
    });
    flushSync();
    stepAnimationFrames(16, 1);
    deviceStore.snapshot = makeOnlineSnapshot({
      revision: 14,
      inputSource: 'Bluetooth',
      muted: false,
      masterVolume: 0,
    });
    flushSync();
    stepAnimationFrames(16, 1);
    expect(lastFrame().texts[0]).toBe('-∞ dB');

    // 4. 断连 -> 立即清零
    deviceStore.snapshot = makeOnlineSnapshot({
      revision: 15,
      connected: false,
      masterVolume: 40,
    });
    flushSync();
    stepAnimationFrames(16, 1);
    expect(lastFrame().texts[0]).toBe('-∞ dB');
  });
});
