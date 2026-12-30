import { beforeEach, describe, expect, it } from 'vitest';
import {
  capsuleSdf,
  clearOpticsCache,
  computeDisplacementField,
  getDisplacementMapDataUrl,
  getOpticsCacheSize,
  MAX_OPTICS_CACHE_SIZE,
  quantizeOpticsSpec,
  resolveOpticalFilterParams,
} from '../liquid-optics';

describe('liquid-optics 程序化超椭圆折射贴图、LRU 缓存与 RGB 色散参数', () => {
  beforeEach(() => {
    clearOpticsCache();
  });

  it('capsuleSdf 精确区分内部（负）、边界面与外部圆角区域（正）', () => {
    const w = 120;
    const h = 40;
    const r = 20;
    // 胶囊正中心应等于 -hh = -20
    expect(capsuleSdf(w / 2, h / 2, w, h, r)).toBeCloseTo(-20, 4);
    // 上边中点精确位于边界 0
    expect(capsuleSdf(w / 2, 0, w, h, r)).toBeCloseTo(0, 4);
    // 左上外角（0,0）在胶囊圆角之外，应为正值
    expect(capsuleSdf(0, 0, w, h, r)).toBeGreaterThan(5);
  });

  it('computeDisplacementField 保证中心 65% 平坦零位移且外围 25–35% 呈现对称 Snell 折射', () => {
    const field = computeDisplacementField({
      width: 120,
      height: 60,
      cornerRadius: 24,
      bevelRatio: 0.34,
      lensMagnify: 0,
    });

    const pixelAt = (x: number, y: number) => {
      const idx = (y * field.width + x) * 4;
      return {
        r: field.data[idx],
        g: field.data[idx + 1],
        b: field.data[idx + 2],
        a: field.data[idx + 3],
      };
    };

    // 中心平坦核心区必须严格 R=128, G=128（零位移，保障文字 100% 锐利）
    for (let y = 20; y <= 40; y += 4) {
      for (let x = 35; x <= 85; x += 5) {
        const p = pixelAt(x, y);
        expect(p).toEqual({ r: 128, g: 128, b: 128, a: 255 });
      }
    }

    // 左右外围倒角区应有对称且相反方向的 X 折射位移
    const leftRim = pixelAt(4, 30);
    const rightRim = pixelAt(115, 30);
    expect(leftRim.r).not.toBe(128);
    expect(rightRim.r).not.toBe(128);
    expect(Math.sign(leftRim.r - 128)).toBe(-Math.sign(rightRim.r - 128));
    expect(Math.abs(leftRim.r - 128)).toBeCloseTo(Math.abs(rightRim.r - 128), 0);

    // 上下外围倒角区应有对称且相反方向的 Y 折射位移
    const topRim = pixelAt(60, 3);
    const bottomRim = pixelAt(60, 56);
    expect(topRim.g).not.toBe(128);
    expect(bottomRim.g).not.toBe(128);
    expect(Math.sign(topRim.g - 128)).toBe(-Math.sign(bottomRim.g - 128));

    // 圆角外部像素应保持中性 128
    expect(pixelAt(0, 0)).toEqual({ r: 128, g: 128, b: 128, a: 255 });
  });

  it('LRU 缓存严格遵循上限 24 张并按尺寸桶复用 PNG Data URL', () => {
    const first = getDisplacementMapDataUrl({ width: 122, height: 39, cornerRadius: 19 });
    expect(first.fromCache).toBe(false);
    expect(first.dataUrl.startsWith('data:image/png;base64,')).toBe(true);

    // 落入同一量化尺寸桶的请求必须命中缓存
    const bucketHit = getDisplacementMapDataUrl({ width: 126, height: 41, cornerRadius: 20 });
    expect(bucketHit.key).toBe(first.key);
    expect(bucketHit.fromCache).toBe(true);
    expect(getOpticsCacheSize()).toBe(1);

    // 生成超过上限的独立尺寸桶，验证 LRU 严格不超 24 张
    for (let i = 0; i < MAX_OPTICS_CACHE_SIZE + 14; i += 1) {
      getDisplacementMapDataUrl({
        width: 48 + i * 16,
        height: 24 + (i % 6) * 8,
        cornerRadius: 8 + (i % 4) * 4,
      });
    }
    expect(getOpticsCacheSize()).toBe(MAX_OPTICS_CACHE_SIZE);

    // 确认量化输出尺寸始终紧凑以控体积与耗时
    const q = quantizeOpticsSpec({ width: 520, height: 220, cornerRadius: 48 });
    expect(q.texWidth).toBeLessThanOrEqual(160);
    expect(q.texHeight).toBeLessThanOrEqual(160);
  });

  it('resolveOpticalFilterParams 区分静息 1-pass 与滑动/通透 3-pass RGB 色散并严守三档阶梯', () => {
    const off = resolveOpticalFilterParams({ mode: 'off', intensity: 'vivid', motion: 1 });
    expect(off.enabled).toBe(false);
    expect(off.scaleBase).toBe(0);
    expect(off.magnification).toBe(1);

    const frosted = resolveOpticalFilterParams({ mode: 'frosted', intensity: 'vivid', motion: 1 });
    expect(frosted.enabled).toBe(false);

    const reduced = resolveOpticalFilterParams({
      mode: 'liquid',
      intensity: 'vivid',
      motion: 1,
      reducedMotion: true,
    });
    expect(reduced.enabled).toBe(false);

    // 静息态（subtle/balanced）走 1-pass，零冗余色散开销
    const restSubtle = resolveOpticalFilterParams({
      mode: 'liquid',
      intensity: 'subtle',
      motion: 0,
      variant: 'capsule',
    });
    const restBalanced = resolveOpticalFilterParams({
      mode: 'liquid',
      intensity: 'balanced',
      motion: 0,
      variant: 'capsule',
    });
    const restVivid = resolveOpticalFilterParams({
      mode: 'liquid',
      intensity: 'vivid',
      motion: 0,
      variant: 'capsule',
    });
    expect(restSubtle.useRgbDispersion).toBe(false);
    expect(restBalanced.useRgbDispersion).toBe(false);
    expect(restVivid.useRgbDispersion).toBe(true);
    expect(restSubtle.scaleBase).toBeLessThan(restBalanced.scaleBase);
    expect(restBalanced.scaleBase).toBeLessThan(restVivid.scaleBase);

    // 滑动/拖动瞬间启用 3-pass RGB 棱镜色散（R=1.14x > G=1.0x > B=0.86x）并抬升位移尺度至 20..26 与放大率至 1.11
    const moving = resolveOpticalFilterParams({
      mode: 'liquid',
      intensity: 'balanced',
      motion: 1,
      variant: 'capsule',
    });
    expect(moving.useRgbDispersion).toBe(true);
    expect(moving.scaleBase).toBeGreaterThanOrEqual(20);
    expect(moving.scaleBase).toBeLessThanOrEqual(26);
    expect(moving.scaleR / moving.scaleG).toBeCloseTo(1.14, 2);
    expect(moving.scaleB / moving.scaleG).toBeCloseTo(0.86, 2);
    expect(moving.magnification).toBeCloseTo(1.11, 3);
    expect(moving.rimBrightness).toBeGreaterThan(1.3);
  });

  it('LiquidGlassSegment、LiquidCardSelector 与 GlassSurfaceCard 严守全端 WebGL2 同源折射与零 feDisplacementMap 不变量', async () => {
    const fs = await import('node:fs');
    const path = await import('node:path');

    const segmentSource = fs.readFileSync(
      path.resolve(import.meta.dirname, '../../components/ui/LiquidGlassSegment.svelte'),
      'utf8',
    );
    // 全平台统一采用 WebGL2 光学液滴覆层与 3-DOF 果冻物理引擎，禁止遗留 SVG 位移滤镜与克隆镜像层
    expect(segmentSource).not.toContain('var(--color-studio-surface) 92%');
    expect(segmentSource).not.toContain('focus-visible:ring-2');
    expect(segmentSource).not.toContain('<feDisplacementMap');
    expect(segmentSource).not.toContain('#mm3a-lens-');
    expect(segmentSource).not.toContain('lg-seg-mirror');
    expect(segmentSource).not.toContain('isAppleWebKit');
    expect(segmentSource).toContain('overflow: visible;');
    expect(segmentSource).toContain('data-kbd-focus=');
    expect(segmentSource).toContain('data-optical-engine=');
    expect(segmentSource).toContain('LiquidGlassDropletCanvas');
    expect(segmentSource).toContain('createDualClockScheduler');
    expect(segmentSource).toContain('computeRheologyDropletScale');
    expect(segmentSource).toContain('computeJellyImpactImpulse');
    expect(segmentSource).toContain('computeDockRubberBandTransform');

    const dropletCanvasSource = fs.readFileSync(
      path.resolve(import.meta.dirname, '../../components/ui/LiquidGlassDropletCanvas.svelte'),
      'utf8',
    );
    expect(dropletCanvasSource).toContain('data-optical-engine=');
    expect(dropletCanvasSource).toContain('data-gl-active=');
    expect(dropletCanvasSource).toContain('data-droplet-alpha=');
    expect(dropletCanvasSource).toContain('data-dispersion-gain=');
    expect(dropletCanvasSource).toContain('data-jelly-energy=');
    expect(dropletCanvasSource).not.toContain('<feDisplacementMap');

    const loupeSource = fs.readFileSync(
      path.resolve(import.meta.dirname, '../../components/GlassSurfaceCard.svelte'),
      'utf8',
    );
    expect(loupeSource).toContain('glass-optical-loupe-gl');
    expect(loupeSource).toContain('LiquidGlassGlEngine');
    expect(loupeSource).toContain('data-optical-engine=');
    expect(loupeSource).not.toContain('#mm3a-lens-loupe');
    expect(loupeSource).not.toContain('<feDisplacementMap');
    expect(loupeSource).not.toContain('isAppleWebKit');

    const cardSelectorSource = fs.readFileSync(
      path.resolve(import.meta.dirname, '../../components/ui/LiquidCardSelector.svelte'),
      'utf8',
    );
    expect(cardSelectorSource).toContain('overflow-visible');
    expect(cardSelectorSource).toContain('data-kbd-focus=');
    expect(cardSelectorSource).toContain('LIQUID_JELLY_SPRING');
  });
});
