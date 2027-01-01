import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { i18nStore } from '../../lib/stores';
import {
  measureSegmentTrackRects,
  resolveThumbDomTransform,
} from '../../lib/ui-engines/thumb-dom-sync';
import GlassAndMotionCard from '../settings/GlassAndMotionCard.svelte';
import LiquidGlassSegment from '../ui/LiquidGlassSegment.svelte';

function collectSourceFiles(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      collectSourceFiles(full, out);
    } else if (entry.isFile() && /\.(?:svelte|ts|css)$/.test(entry.name)) {
      out.push(full);
    }
  }
  return out;
}

describe('同心圆角与 Tailwind v4 自定义属性 calc() 合法性门禁', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    vi.restoreAllMocks();
    host.remove();
  });

  it('全仓 apps/studio/src 零非法无空格 [--*:calc(...)] CSS 自定义属性写法', () => {
    const srcRoot = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
    const files = collectSourceFiles(srcRoot);
    const invalidCalcPattern =
      /\[--[a-zA-Z0-9_-]+:[^\]]*calc\([^)\]]*?(?:\)[+-]|[0-9a-zA-Z%][+-]\d)/;

    const violations: string[] = [];
    for (const file of files) {
      const rel = relative(srcRoot, file).replace(/\\/g, '/');
      if (rel === 'components/__tests__/ConcentricRadii.test.ts') continue;
      const content = readFileSync(file, 'utf8');
      if (invalidCalcPattern.test(content)) {
        violations.push(rel);
      }
    }

    expect(violations).toEqual([]);
  });

  it('GlassAndMotionCard 材质、光感与动效分段均使用有机胶囊圆角与统一居中对齐', () => {
    instance = mount(GlassAndMotionCard, {
      target: host,
      props: {},
    });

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

    instance = mount(LiquidGlassSegment, {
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
    });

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

  it('全仓单行胶囊、多行柔角分段与对齐契约全量达标', () => {
    const srcRoot = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
    const appCss = readFileSync(join(srcRoot, 'app.css'), 'utf8');
    expect(appCss).toContain('--studio-radius-segment: 18px;');
    expect(appCss).toContain('--studio-radius-segment-inner: 14px;');

    const files = collectSourceFiles(srcRoot).filter((f) => f.endsWith('.svelte'));
    const segmentRe = /<LiquidGlassSegment\b([\s\S]*?)>/g;

    const wrapPillViolations: string[] = [];
    const wrapTightRadiusViolations: string[] = [];
    const singleRowBoxyViolations: string[] = [];
    const horizontalAlignViolations: string[] = [];

    for (const file of files) {
      const rel = relative(srcRoot, file).replace(/\\/g, '/');
      const content = readFileSync(file, 'utf8');
      for (const match of content.matchAll(segmentRe)) {
        const props = match[1];
        const isWrap = /layout=["']wrap["']/.test(props);
        const isVertical = /orientation=["']vertical["']/.test(props);
        if (isWrap) {
          if (/(?:rounded-full|--lg-seg-track-radius:9999px|shape=["']pill["'])/.test(props)) {
            wrapPillViolations.push(rel);
          }
          if (/rounded-\[var\(--studio-radius-control\)\]/.test(props)) {
            wrapTightRadiusViolations.push(rel);
          }
          continue;
        }
        if (!isVertical) {
          if (
            /rounded-\[var\(--studio-radius-|--lg-seg-track-radius:var\(--studio-radius-|--lg-seg-thumb-radius:var\(--studio-radius-/.test(
              props,
            )
          ) {
            singleRowBoxyViolations.push(rel);
          }
          if (/\b(?:text-left|items-start)\b/.test(props)) {
            horizontalAlignViolations.push(rel);
          }
        }
      }
    }
    expect(wrapPillViolations).toEqual([]);
    expect(wrapTightRadiusViolations).toEqual([]);
    expect(singleRowBoxyViolations).toEqual([]);
    expect(horizontalAlignViolations).toEqual([]);

    const eqStripSrc = readFileSync(join(srcRoot, 'components/eq/EqChannelStrip.svelte'), 'utf8');
    expect(eqStripSrc).not.toContain('trackClass="h-7 rounded-full p-0.5');

    const backupSrc = readFileSync(join(srcRoot, 'components/DataBackupCard.svelte'), 'utf8');
    expect(backupSrc).toContain(
      'itemClass="flex items-center justify-center rounded-full px-3 py-1.5 text-center text-xs font-medium"',
    );

    const aiEditorSrc = readFileSync(
      join(srcRoot, 'components/ai/AiProfileEditorModal.svelte'),
      'utf8',
    );
    expect(aiEditorSrc).toContain('slotName="ai-provider-protocol"');
  });
});
