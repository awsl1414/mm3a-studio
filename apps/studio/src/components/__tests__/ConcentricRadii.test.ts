import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { capabilitiesForTrack, createDisconnectedSnapshot } from '../../lib/constants';
import { aiStore, deviceStore, eqWorkbenchStore, i18nStore } from '../../lib/stores';
import {
  measureSegmentTrackRects,
  resolveThumbDomTransform,
} from '../../lib/ui-engines/thumb-dom-sync';
import AiProfileEditorModal from '../ai/AiProfileEditorModal.svelte';
import DataBackupCard from '../DataBackupCard.svelte';
import EqChannelStrip from '../eq/EqChannelStrip.svelte';
import GlassAndMotionCard from '../settings/GlassAndMotionCard.svelte';
import LiquidGlassSegment from '../ui/LiquidGlassSegment.svelte';

describe('同心圆角与分段控件渲染契约门禁', () => {
  let host: HTMLDivElement;
  let mounted: Array<ReturnType<typeof mount>> = [];
  let prevSnapshot: typeof deviceStore.snapshot;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    mounted = [];
    prevSnapshot = deviceStore.snapshot;
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    for (const inst of mounted) {
      void unmount(inst);
    }
    mounted = [];
    deviceStore.snapshot = prevSnapshot;
    vi.restoreAllMocks();
    host.remove();
  });

  it('单行水平与纵向 LiquidGlassSegment 分别呈现胶囊圆角/居中对齐与纵向左对齐，且交互切项即时同步', () => {
    const horizontalChanged = vi.fn();
    const verticalChanged = vi.fn();
    const items = [{ id: 'a' }, { id: 'b' }, { id: 'c' }] as const;
    const itemSnippet = createRawSnippet<[{ item: { id: string } }]>((getProps) => ({
      render: () => `<span>${getProps().item.id}</span>`,
    }));

    mounted.push(
      mount(LiquidGlassSegment, {
        target: host,
        props: {
          items,
          value: 'a',
          orientation: 'horizontal',
          shape: 'pill',
          ariaLabel: '单行胶囊测试',
          slotName: 'single-row-pill-test',
          onChange: horizontalChanged,
          item: itemSnippet,
        },
      }),
    );
    mounted.push(
      mount(LiquidGlassSegment, {
        target: host,
        props: {
          items,
          value: 'a',
          orientation: 'vertical',
          bare: true,
          ariaLabel: '纵向导航测试',
          slotName: 'vertical-nav-test',
          onChange: verticalChanged,
          item: itemSnippet,
        },
      }),
    );
    flushSync();

    const hTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="single-row-pill-test"]',
    );
    const vTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="vertical-nav-test"]',
    );
    expect(hTrack?.dataset.shape).toBe('pill');
    expect(hTrack?.dataset.orientation).toBe('horizontal');
    expect(vTrack?.dataset.orientation).toBe('vertical');

    const hBtns = Array.from(
      hTrack?.querySelectorAll<HTMLButtonElement>('button[data-segment-id]') ?? [],
    );
    const vBtns = Array.from(
      vTrack?.querySelectorAll<HTMLButtonElement>('button[data-segment-id]') ?? [],
    );
    expect(hBtns).toHaveLength(3);
    expect(vBtns).toHaveLength(3);
    for (const btn of hBtns) {
      expect(btn.classList.contains('text-center')).toBe(true);
      expect(btn.classList.contains('text-left')).toBe(false);
    }
    for (const btn of vBtns) {
      expect(btn.classList.contains('text-left')).toBe(true);
    }

    hBtns[1].click();
    vBtns[2].click();
    flushSync();
    expect(horizontalChanged).toHaveBeenCalledWith('b');
    expect(verticalChanged).toHaveBeenCalledWith('c');
  });

  it('GlassAndMotionCard 材质、光感与动效分段均使用有机胶囊圆角与统一居中对齐', () => {
    mounted.push(
      mount(GlassAndMotionCard, {
        target: host,
        props: {},
      }),
    );

    const modeTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="glass-surface-mode"]',
    );
    const intensityTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="glass-surface-intensity"]',
    );
    const motionTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="motion-kinetics-style"]',
    );
    expect(modeTrack).not.toBeNull();
    expect(intensityTrack).not.toBeNull();
    expect(motionTrack).not.toBeNull();

    for (const track of [modeTrack, intensityTrack, motionTrack]) {
      expect(track?.dataset.shape).toBe('pill');
      expect(track?.className).toContain('rounded-full');
      expect(track?.className).toContain('[--lg-seg-track-radius:9999px]');
      expect(track?.className).toContain('[--lg-seg-thumb-radius:9999px]');
      expect(track?.className).not.toContain('[--lg-seg-track-radius:var(--studio-radius-inner)]');
      expect(track?.className).not.toContain('calc(var(--studio-radius-inner)-');
      const btns = Array.from(
        track?.querySelectorAll<HTMLButtonElement>('button[data-segment-id]') ?? [],
      );
      expect(btns.length).toBeGreaterThanOrEqual(3);
      for (const btn of btns) {
        expect(btn.className).toContain('items-center');
        expect(btn.className).toContain('justify-center');
        expect(btn.className).toContain('text-center');
        expect(btn.className).not.toContain('items-start');
        expect(btn.className).not.toContain('text-left');
      }
    }
  });

  it('多行换行 LiquidGlassSegment 强制同心圆角矩形且跨行悬停零非等比 scale 椭圆拉伸', async () => {
    const items = [
      { id: 'Flat' },
      { id: 'Music' },
      { id: 'Movie' },
      { id: 'Game' },
      { id: 'CustomPeq' },
    ] as const;

    const itemSnippet = createRawSnippet<[{ item: { id: string } }]>((getProps) => ({
      render: () => `<span>${getProps().item.id}</span>`,
    }));

    mounted.push(
      mount(LiquidGlassSegment, {
        target: host,
        props: {
          items,
          value: 'Flat',
          layout: 'wrap',
          shape: 'pill',
          ariaLabel: '快捷音效',
          slotName: 'console-quick-eq-test',
          trackClass: 'w-full gap-1 p-1 rounded-full',
          itemClass: 'flex flex-auto items-center justify-center px-1.5 py-1.5 text-[11px]',
          onChange: () => {},
          item: itemSnippet,
        },
      }),
    );

    const track = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="console-quick-eq-test"]',
    );
    expect(track).not.toBeNull();
    // layout="wrap" 严禁退化为 9999px pill，强制回落同心圆角矩形
    expect(track?.dataset.shape).toBe('rect');
    expect(track?.style.getPropertyValue('--lg-seg-track-radius')).not.toBe('9999px');
    expect(track?.style.getPropertyValue('--lg-seg-thumb-radius')).not.toBe('9999px');
    expect(track?.className).not.toMatch(/\bgap-1\b.*\bgap-1\b/);

    const buttons = Array.from(host.querySelectorAll<HTMLButtonElement>('button[data-segment-id]'));
    expect(buttons).toHaveLength(5);

    const mockRect = (left: number, top: number, width: number, height: number): DOMRect =>
      ({
        left,
        top,
        width,
        height,
        right: left + width,
        bottom: top + height,
        x: left,
        y: top,
        toJSON: () => ({}),
      }) as DOMRect;

    vi.spyOn(track as HTMLElement, 'getBoundingClientRect').mockReturnValue(
      mockRect(10, 20, 326, 68),
    );
    const rects = [
      mockRect(14, 24, 76, 28),
      mockRect(94, 24, 76, 28),
      mockRect(174, 24, 76, 28),
      mockRect(254, 24, 76, 28),
      mockRect(14, 56, 316, 28),
    ];
    buttons.forEach((btn, idx) => {
      vi.spyOn(btn, 'getBoundingClientRect').mockReturnValue(rects[idx]);
    });

    // 刷新批处理测量（微任务）
    await Promise.resolve();
    await Promise.resolve();
    flushSync();

    // 先悬停第 1 行窄项（76px），再悬停第 2 行全宽项 自定义 PEQ（316px）
    buttons[1].dispatchEvent(new PointerEvent('pointerenter', { bubbles: true }));
    flushSync();
    buttons[4].dispatchEvent(new PointerEvent('pointerenter', { bubbles: true }));
    flushSync();

    const hoverPill = host.querySelector<HTMLElement>('.lg-seg-hover-pill');
    expect(hoverPill).not.toBeNull();
    expect(hoverPill?.dataset.hoverVisible).toBe('1');
    expect(Number.parseFloat(hoverPill?.style.width ?? '')).toBeCloseTo(316, 1);
    expect(Number.parseFloat(hoverPill?.style.height ?? '')).toBeCloseTo(28, 1);
    expect(hoverPill?.style.transform).toContain('translate3d(4.00px, 36.00px, 0)');
    expect(hoverPill?.style.transform).not.toContain('scale(');
  });

  it('resolveThumbDomTransform 在等宽微伸缩期零布局写回、跨不等宽多行期直写尺寸杜绝椭圆拉伸', () => {
    const el = document.createElement('div');
    el.style.width = '76px';
    el.style.height = '28px';

    // 等宽微弹（8% 差异）：走纯 GPU scale，零 width/height 写入
    const equalStep = resolveThumbDomTransform({
      thumbEl: el,
      baseW: 76,
      baseH: 28,
      curX: 20,
      curY: 4,
      curW: 82,
      curH: 28,
      scaleX: 1,
      scaleY: 1,
      wasSizeOverridden: false,
    });
    expect(equalStep.sizeOverridden).toBe(false);
    expect(el.style.width).toBe('76px');
    expect(equalStep.transform).toContain('scale(');

    // 跨行不等宽跳变（316px vs 76px = 4.16x）：直写尺寸，禁止 4.16x scale 拉伸圆角
    const multiRowStep = resolveThumbDomTransform({
      thumbEl: el,
      baseW: 76,
      baseH: 28,
      curX: 4,
      curY: 36,
      curW: 316,
      curH: 28,
      scaleX: 1,
      scaleY: 1,
      wasSizeOverridden: false,
    });
    expect(multiRowStep.sizeOverridden).toBe(true);
    expect(Number.parseFloat(el.style.width)).toBeCloseTo(316, 1);
    expect(Number.parseFloat(el.style.height)).toBeCloseTo(28, 1);
    expect(multiRowStep.transform).toBe('translate3d(4.00px, 36.00px, 0)');

    // 落位后恢复基准尺寸绑定
    const settled = resolveThumbDomTransform({
      thumbEl: el,
      baseW: 76,
      baseH: 28,
      curX: 4,
      curY: 4,
      curW: 76,
      curH: 28,
      scaleX: 1,
      scaleY: 1,
      wasSizeOverridden: true,
    });
    expect(settled.sizeOverridden).toBe(false);
    expect(el.style.width).toBe('76px');
    expect(el.style.height).toBe('28px');
    expect(settled.transform).toBe('translate3d(4.00px, 4.00px, 0)');

    // 轨道 1px 边框时（clientLeft=1, clientTop=1）以 padding-box 为原点，消除 +1px 偏移
    const track = document.createElement('div');
    const btn = document.createElement('button');
    Object.defineProperty(track, 'clientLeft', { value: 1 });
    Object.defineProperty(track, 'clientTop', { value: 1 });
    vi.spyOn(track, 'getBoundingClientRect').mockReturnValue({
      left: 100,
      top: 200,
      width: 300,
      height: 40,
      right: 400,
      bottom: 240,
      x: 100,
      y: 200,
      toJSON: () => ({}),
    } as DOMRect);
    vi.spyOn(btn, 'getBoundingClientRect').mockReturnValue({
      left: 105,
      top: 205,
      width: 80,
      height: 30,
      right: 185,
      bottom: 235,
      x: 105,
      y: 205,
      toJSON: () => ({}),
    } as DOMRect);
    const measured = measureSegmentTrackRects(track, 1, [btn]);
    expect(measured?.rects[0]).toEqual({ x: 4, y: 4, w: 80, h: 30 });
  });

  it('真实挂载 EqChannelStrip、DataBackupCard 与 AiProfileEditorModal：分段槽位、胶囊圆角与居中对齐达标', () => {
    const eighteenBands = Array.from({ length: 18 }, (_, index) => ({
      index,
      freq_hz: 60 + index * 200,
      q: 1.0,
      gain_db: 0,
      filter_type: 'Peaking' as const,
    }));
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: true,
      firmwareTrack: 'V2Full',
      capabilities: capabilitiesForTrack('V2Full'),
      peqBands: eighteenBands,
    };
    eqWorkbenchStore.syncFromDevice(eighteenBands, 0);

    mounted.push(mount(EqChannelStrip, { target: host }));
    mounted.push(mount(DataBackupCard, { target: host }));
    mounted.push(
      mount(AiProfileEditorModal, {
        target: host,
        props: {
          open: true,
          store: aiStore,
          onOpenChange: () => {},
        },
      }),
    );
    flushSync();

    // EqChannelStrip 18 段双排/Bank 分段采用合规轨道容器而非硬编码 h-7 p-0.5
    const eqBankTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="eq-channel-bank-switcher"]',
    );
    expect(eqBankTrack).not.toBeNull();
    expect(eqBankTrack?.dataset.shape).toBe('pill');
    expect(eqBankTrack?.className).not.toContain('h-7 rounded-full p-0.5');

    // DataBackupCard 导入策略分段全部居中胶囊对齐
    const backupTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="settings-backup-import-mode"]',
    );
    expect(backupTrack).not.toBeNull();
    const backupBtns = Array.from(
      backupTrack?.querySelectorAll<HTMLButtonElement>('button[data-segment-id]') ?? [],
    );
    expect(backupBtns.length).toBeGreaterThanOrEqual(2);
    for (const btn of backupBtns) {
      expect(btn.className).toContain('items-center');
      expect(btn.className).toContain('justify-center');
      expect(btn.className).toContain('text-center');
    }

    // AiProfileEditorModal 协议选择器挂载在 Portal 内并保持可点击切换
    const protocolTrack = document.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="ai-provider-protocol"]',
    );
    expect(protocolTrack).not.toBeNull();
    const protocolBtns = Array.from(
      protocolTrack?.querySelectorAll<HTMLButtonElement>('button[data-segment-id]') ?? [],
    );
    expect(protocolBtns).toHaveLength(4);
    protocolBtns[3].click();
    flushSync();
    expect(protocolBtns[3].getAttribute('data-active')).toBe('1');
  });
});
