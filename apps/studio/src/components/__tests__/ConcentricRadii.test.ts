import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { i18nStore } from '../../lib/stores';
import GlassSurfaceCard from '../GlassSurfaceCard.svelte';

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

  it('GlassSurfaceCard 材质与动效分段轨道移除非法 thumb-radius 覆盖并保持光学实验室 inner 圆角', () => {
    instance = mount(GlassSurfaceCard, {
      target: host,
      props: { active: false },
    });

    const lab = host.querySelector<HTMLDivElement>('[data-testid="glass-optical-lab"]');
    expect(lab).not.toBeNull();
    expect(lab?.className).toContain('rounded-[var(--studio-radius-inner)]');

    const modeTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="glass-surface-mode"]',
    );
    const motionTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="motion-kinetics-style"]',
    );
    expect(modeTrack).not.toBeNull();
    expect(motionTrack).not.toBeNull();

    for (const track of [modeTrack, motionTrack]) {
      expect(track?.className).toContain('[--lg-seg-track-radius:var(--studio-radius-inner)]');
      expect(track?.className).not.toContain('calc(var(--studio-radius-inner)-');
    }
  });
});
