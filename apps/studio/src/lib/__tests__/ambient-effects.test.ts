import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  type AmbientEffectMode,
  type AmbientEngineConfig,
  BURST_MAX_LIFETIME_SEC,
  BURST_PARTICLE_MAX,
  BURST_PARTICLE_MIN,
  type BurstVariant,
  createAmbientEngineState,
  festivalBurstPalette,
  hasActiveRenderWork,
  INTENSITY_PROFILES,
  reconfigureAmbientEngine,
  renderAmbientFrame,
  resizeAmbientEngine,
  spawnBurst,
  stepAmbientEngine,
} from '../ambient-effects-engine';
import {
  ALL_FESTIVAL_IDS,
  advanceSecretKeywordBuffer,
  LUNAR_FESTIVAL_TABLE,
  resolveFestivalId,
  SECRET_ACOUSTIC_QUOTE_COUNT,
  SECRET_KEYWORD_WINDOW_LEN,
} from '../easter-eggs';
import { I18nStore } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import { AmbientStore, dropKindsForFestival, type FallingDropKind } from '../stores/ambient.svelte';
import { LogsStore } from '../stores/logs.svelte';
import { ThemeStore } from '../stores/theme.svelte';
import type { FestivalId } from '../types';

function createSeededRng(seed = 42): () => number {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return state / 0x1_0000_0000;
  };
}

function createMockCanvas2dContext(): CanvasRenderingContext2D {
  const gradientStub = { addColorStop: vi.fn() };
  return {
    save: vi.fn(),
    restore: vi.fn(),
    setTransform: vi.fn(),
    clearRect: vi.fn(),
    translate: vi.fn(),
    rotate: vi.fn(),
    scale: vi.fn(),
    beginPath: vi.fn(),
    closePath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    bezierCurveTo: vi.fn(),
    quadraticCurveTo: vi.fn(),
    arc: vi.fn(),
    ellipse: vi.fn(),
    fill: vi.fn(),
    stroke: vi.fn(),
    fillRect: vi.fn(),
    fillText: vi.fn(),
    createLinearGradient: vi.fn(() => gradientStub),
    createRadialGradient: vi.fn(() => gradientStub),
    globalAlpha: 1,
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    lineCap: 'butt',
    lineJoin: 'miter',
    font: '',
    textAlign: 'start',
    textBaseline: 'alphabetic',
  } as unknown as CanvasRenderingContext2D;
}

describe('全屏氛围粒子物理与 15 节气绘制引擎（ambient-effects-engine）', () => {
  const baseConfig: AmbientEngineConfig = {
    effect: 'off',
    intensity: 'balanced',
    scheme: 'dark',
    festival: null,
    width: 1200,
    height: 760,
  };

  it('默认 off 状态严格分配 0 粒子、0 极光并报告 0 渲染任务（0 RAF / 0% CPU）', () => {
    const state = createAmbientEngineState(baseConfig, createSeededRng(1));
    expect(state.particles).toHaveLength(0);
    expect(state.ribbons).toHaveLength(0);
    expect(state.meteors).toHaveLength(0);
    expect(state.burstParticles).toHaveLength(0);
    expect(hasActiveRenderWork(state)).toBe(false);

    stepAmbientEngine(state, { dtSec: 0.016 }, createSeededRng(2));
    expect(state.particles).toHaveLength(0);
    expect(hasActiveRenderWork(state)).toBe(false);
  });

  it('snowfall 包含三层景深粒子、明暗主题独立配色，并受鼠标指针拂风力场驱动', () => {
    const darkSnow = createAmbientEngineState(
      { ...baseConfig, effect: 'snowfall', scheme: 'dark' },
      createSeededRng(7),
    );
    const lightSnow = createAmbientEngineState(
      { ...baseConfig, effect: 'snowfall', scheme: 'light' },
      createSeededRng(7),
    );

    const kinds = new Set(darkSnow.particles.map((p) => p.kind));
    expect(kinds.has('snow-bokeh')).toBe(true);
    expect(kinds.has('snow-fluff')).toBe(true);
    expect(kinds.has('snow-crystal')).toBe(true);
    expect(lightSnow.particles.every((p) => p.color.toLowerCase() !== '#ffffff')).toBe(true);

    const noWind = createAmbientEngineState(
      { ...baseConfig, effect: 'snowfall', scheme: 'dark' },
      createSeededRng(13),
    );
    const withWind = createAmbientEngineState(
      { ...baseConfig, effect: 'snowfall', scheme: 'dark' },
      createSeededRng(13),
    );
    const target = noWind.particles[Math.floor(noWind.particles.length / 2)];
    const px = target.x - 20;
    const py = target.y;

    stepAmbientEngine(noWind, { dtSec: 0.032 }, createSeededRng(99));
    stepAmbientEngine(
      withWind,
      { dtSec: 0.032, pointer: { x: px, y: py, vx: 320, vy: 0, active: true } },
      createSeededRng(99),
    );

    const movedNoWind = noWind.particles[Math.floor(noWind.particles.length / 2)];
    const movedWithWind = withWind.particles[Math.floor(withWind.particles.length / 2)];
    expect(movedWithWind.x).toBeGreaterThan(movedNoWind.x + 1.5);
  });

  it('sakura-petals 推进 3D 翻滚相位并按强度严格约束密度与透明度上限', () => {
    const subtle = createAmbientEngineState(
      { ...baseConfig, effect: 'sakura-petals', intensity: 'subtle' },
      createSeededRng(21),
    );
    const balanced = createAmbientEngineState(
      { ...baseConfig, effect: 'sakura-petals', intensity: 'balanced' },
      createSeededRng(21),
    );
    const vivid = createAmbientEngineState(
      { ...baseConfig, effect: 'sakura-petals', intensity: 'vivid' },
      createSeededRng(21),
    );

    expect(subtle.particles.length).toBeLessThan(balanced.particles.length);
    expect(balanced.particles.length).toBeLessThan(vivid.particles.length);

    const petalBefore = balanced.particles.find((p) => p.kind === 'sakura-petal');
    expect(petalBefore).toBeDefined();
    const flipBefore = petalBefore?.flipPhase ?? 0;

    stepAmbientEngine(balanced, { dtSec: 0.04 }, createSeededRng(22));
    expect(petalBefore?.flipPhase).not.toBe(flipBefore);

    for (const [level, engine] of [
      ['subtle', subtle],
      ['balanced', balanced],
      ['vivid', vivid],
    ] as const) {
      stepAmbientEngine(engine, { dtSec: 0.03 }, createSeededRng(23));
      const maxAllowed = INTENSITY_PROFILES[level].maxAlpha;
      for (const p of engine.particles) {
        expect(p.alpha).toBeLessThanOrEqual(maxAllowed + 1e-6);
      }
    }
  });

  it('starlight-aurora 驱动多层极光丝带并周期性划过流星且自动回收', () => {
    const state = createAmbientEngineState(
      { ...baseConfig, effect: 'starlight-aurora', scheme: 'dark' },
      createSeededRng(31),
    );
    expect(state.ribbons.length).toBeGreaterThanOrEqual(2);
    const initialPhase = state.ribbons[0].phase;

    const rng = createSeededRng(32);
    let sawMeteor = false;
    for (let i = 0; i < 160; i++) {
      stepAmbientEngine(state, { dtSec: 0.05 }, rng);
      if (state.meteors.length > 0) {
        sawMeteor = true;
      }
    }
    expect(state.ribbons[0].phase).not.toBe(initialPhase);
    expect(sawMeteor).toBe(true);
  });

  it('soundwave-fireflies 实时响应 vuLevel 电平调制上浮速度与亮度', () => {
    const quiet = createAmbientEngineState(
      { ...baseConfig, effect: 'soundwave-fireflies' },
      createSeededRng(41),
    );
    const loud = createAmbientEngineState(
      { ...baseConfig, effect: 'soundwave-fireflies' },
      createSeededRng(41),
    );

    expect(quiet.particles.some((p) => p.kind === 'music-note')).toBe(true);
    expect(quiet.particles.some((p) => p.kind === 'firefly-orb')).toBe(true);

    for (let i = 0; i < 12; i++) {
      stepAmbientEngine(quiet, { dtSec: 0.03, vuLevel: 0 }, createSeededRng(42));
      stepAmbientEngine(loud, { dtSec: 0.03, vuLevel: 0.92 }, createSeededRng(42));
    }

    expect(loud.smoothedVu).toBeGreaterThan(0.7);
    expect(quiet.smoothedVu).toBe(0);
    const avgAlphaQuiet =
      quiet.particles.reduce((acc, p) => acc + p.alpha, 0) / quiet.particles.length;
    const avgAlphaLoud =
      loud.particles.reduce((acc, p) => acc + p.alpha, 0) / loud.particles.length;
    expect(avgAlphaLoud).toBeGreaterThan(avgAlphaQuiet);
  });

  it('festive-seasonal 为全部 15 个经典节日与非节日默认态生成定制氛围粒子并支持安全绘制', () => {
    expect(ALL_FESTIVAL_IDS).toHaveLength(15);
    const ctx = createMockCanvas2dContext();
    const festivals: Array<FestivalId | null> = [...ALL_FESTIVAL_IDS, null];

    const expectedSignatureByFestival: Partial<Record<FestivalId, string>> = {
      'lantern-festival': 'sky-lantern',
      'labor-day': 'fresh-leaf',
      'childrens-day': 'paper-plane',
      'dragon-boat': 'bamboo-leaf',
      qixi: 'galaxy-spark',
      'mid-autumn': 'osmanthus-petal',
      'national-day': 'crimson-gold-ribbon',
      '1024-day': 'matrix-glyph',
      halloween: 'ember-spark',
    };

    for (const festival of festivals) {
      const state = createAmbientEngineState(
        { ...baseConfig, effect: 'festive-seasonal', festival },
        createSeededRng(55),
      );
      expect(state.particles.length).toBeGreaterThan(0);
      if (festival && expectedSignatureByFestival[festival]) {
        expect(state.particles.some((p) => p.kind === expectedSignatureByFestival[festival])).toBe(
          true,
        );
      }
      if (festival) {
        expect(festivalBurstPalette(festival, 'dark').length).toBeGreaterThanOrEqual(4);
        expect(festivalBurstPalette(festival, 'light').length).toBeGreaterThanOrEqual(4);
      }
      stepAmbientEngine(state, { dtSec: 0.033 }, createSeededRng(56));
      renderAmbientFrame(ctx, state, 2);
    }

    const modes: AmbientEffectMode[] = [
      'snowfall',
      'sakura-petals',
      'starlight-aurora',
      'soundwave-fireflies',
      'festive-seasonal',
    ];
    for (const effect of modes) {
      const state = createAmbientEngineState(
        { ...baseConfig, effect, scheme: 'light', festival: 'dragon-boat' },
        createSeededRng(57),
      );
      spawnBurst(state, 400, 300, 'light', 'festival', {
        festival: 'dragon-boat',
        rng: createSeededRng(58),
      });
      stepAmbientEngine(state, { dtSec: 0.033, vuLevel: 0.5 }, createSeededRng(59));
      renderAmbientFrame(ctx, state, 2);
    }
    expect(ctx.clearRect).toHaveBeenCalled();
  });

  it('一次性礼花爆破生成 28–42 颗星尘彩屑，受重力阻尼并在 1.6 秒内自动归零回收', () => {
    const state = createAmbientEngineState(baseConfig, createSeededRng(71));
    expect(hasActiveRenderWork(state)).toBe(false);

    const variants: BurstVariant[] = ['gift', 'overdrive', 'celebration', 'festival'];
    for (const variant of variants) {
      const temp = createAmbientEngineState(baseConfig, createSeededRng(72));
      const created = spawnBurst(temp, 520, 280, 'dark', variant, { rng: createSeededRng(73) });
      expect(created.length).toBeGreaterThanOrEqual(BURST_PARTICLE_MIN);
      expect(created.length).toBeLessThanOrEqual(BURST_PARTICLE_MAX);
    }

    const cnyBurst = spawnBurst(state, 500, 300, 'dark', 'festival', {
      festival: 'spring-festival',
      rng: createSeededRng(74),
    });
    const cnyColors = new Set(festivalBurstPalette('spring-festival', 'dark'));
    expect(cnyBurst.every((p) => cnyColors.has(p.color))).toBe(true);
    expect(hasActiveRenderWork(state)).toBe(true);

    reconfigureAmbientEngine(state, { ...baseConfig, effect: 'snowfall' }, createSeededRng(75));
    expect(state.burstParticles.length).toBeGreaterThanOrEqual(BURST_PARTICLE_MIN);

    reconfigureAmbientEngine(state, baseConfig, createSeededRng(76));
    const steps = Math.ceil((BURST_MAX_LIFETIME_SEC + 0.1) / 0.04);
    for (let i = 0; i < steps; i++) {
      stepAmbientEngine(state, { dtSec: 0.04 }, createSeededRng(77 + i));
    }
    expect(state.burstParticles).toHaveLength(0);
    expect(hasActiveRenderWork(state)).toBe(false);
  });

  it('resizeAmbientEngine 平滑重投影粒子坐标并调整目标密度', () => {
    const state = createAmbientEngineState(
      { ...baseConfig, effect: 'snowfall', width: 800, height: 600 },
      createSeededRng(81),
    );
    const firstBeforeX = state.particles[0].x;
    resizeAmbientEngine(state, 1600, 1200, createSeededRng(82));
    expect(state.config.width).toBe(1600);
    expect(state.config.height).toBe(1200);
    expect(state.particles.some((p) => Math.abs(p.x - firstBeforeX * 2) < 1e-6)).toBe(true);
  });
});

describe('15 经典节日日历（2025–2030 精确公历+农历表）与秘密口令状态机', () => {
  it('覆盖 2025–2030 每年春节（除夕–初七）、元宵、端午、七夕、中秋精确日期及边界', () => {
    for (const [yearStr, anchor] of Object.entries(LUNAR_FESTIVAL_TABLE)) {
      const year = Number(yearStr);
      const [cnyM, cnyD] = anchor.springFestivalStart;

      // 除夕前一天非春节
      expect(resolveFestivalId(new Date(year, cnyM - 1, cnyD - 2, 12, 0))).not.toBe(
        'spring-festival',
      );
      // 除夕(-1)至初七(+6)共 8 天全为春节
      for (let offset = -1; offset <= 6; offset++) {
        expect(resolveFestivalId(new Date(year, cnyM - 1, cnyD + offset, 12, 0))).toBe(
          'spring-festival',
        );
      }
      // 初八非春节
      expect(resolveFestivalId(new Date(year, cnyM - 1, cnyD + 7, 12, 0))).not.toBe(
        'spring-festival',
      );
      // 正月十五（正月初一 + 14 天）为元宵节
      expect(resolveFestivalId(new Date(year, cnyM - 1, cnyD + 14, 12, 0))).toBe(
        'lantern-festival',
      );

      // 端午（五月初五）、七夕（七月初七）、中秋（八月十五）
      const [dbM, dbD] = anchor.dragonBoatDay;
      expect(resolveFestivalId(new Date(year, dbM - 1, dbD, 12, 0))).toBe('dragon-boat');
      const [qxM, qxD] = anchor.qixiDay;
      expect(resolveFestivalId(new Date(year, qxM - 1, qxD, 12, 0))).toBe('qixi');
      const [maM, maD] = anchor.midAutumnDay;
      expect(resolveFestivalId(new Date(year, maM - 1, maD, 12, 0))).toBe('mid-autumn');
    }
  });

  it('精准识别全部 10 个公历节日窗口并在普通日期返回 null', () => {
    expect(resolveFestivalId(new Date(2026, 0, 1, 9, 0))).toBe('new-year');
    expect(resolveFestivalId(new Date(2026, 0, 2, 9, 0))).toBeNull();
    expect(resolveFestivalId(new Date(2026, 1, 14, 14, 0))).toBe('valentines');
    expect(resolveFestivalId(new Date(2026, 3, 1, 10, 0))).toBe('april-fools');
    expect(resolveFestivalId(new Date(2026, 4, 1, 10, 0))).toBe('labor-day');
    expect(resolveFestivalId(new Date(2026, 4, 3, 18, 0))).toBe('labor-day');
    expect(resolveFestivalId(new Date(2026, 4, 4, 10, 0))).toBeNull();
    expect(resolveFestivalId(new Date(2026, 4, 20, 19, 0))).toBe('520-day');
    expect(resolveFestivalId(new Date(2026, 5, 1, 12, 0))).toBe('childrens-day');
    expect(resolveFestivalId(new Date(2026, 9, 1, 10, 0))).toBe('national-day');
    expect(resolveFestivalId(new Date(2026, 9, 3, 20, 0))).toBe('national-day');
    expect(resolveFestivalId(new Date(2026, 9, 4, 10, 0))).toBeNull();
    expect(resolveFestivalId(new Date(2026, 9, 24, 15, 0))).toBe('1024-day');
    expect(resolveFestivalId(new Date(2026, 9, 31, 22, 0))).toBe('halloween');
    expect(resolveFestivalId(new Date(2026, 11, 24, 20, 0))).toBe('christmas');
    expect(resolveFestivalId(new Date(2026, 11, 25, 10, 0))).toBe('christmas');
    expect(resolveFestivalId(new Date(2026, 11, 26, 18, 0))).toBe('christmas');
    expect(resolveFestivalId(new Date(2026, 11, 27, 10, 0))).toBeNull();
    expect(resolveFestivalId(new Date(2026, 6, 15, 12, 0))).toBeNull();
  });

  it('秘密口令匹配器支持 12 字符滑动窗口、忽略修饰键并在命中后立即清空防连发', () => {
    expect(SECRET_ACOUSTIC_QUOTE_COUNT).toBe(12);

    const feed = (keys: string[]) => {
      let buffer = '';
      const matched: string[] = [];
      for (const k of keys) {
        const res = advanceSecretKeywordBuffer(buffer, k);
        buffer = res.nextBuffer;
        if (res.matched) matched.push(res.matched);
      }
      return { buffer, matched };
    };

    const snowRun = feed(['x', 'y', 'Shift', 'S', 'n', 'o', 'w']);
    expect(snowRun.matched).toEqual(['snow']);
    expect(snowRun.buffer).toBe('');

    const multiRun = feed([...'abcxmasdefgifthijSakura']);
    expect(multiRun.matched).toEqual(['xmas', 'gift', 'sakura']);
    expect(multiRun.buffer).toBe('');

    const longNoise = feed([...'abcdefghijklmnop']);
    expect(longNoise.buffer.length).toBe(SECRET_KEYWORD_WINDOW_LEN);
    expect(longNoise.matched).toEqual([]);

    const withBackspace = feed(['s', 'n', 'z', 'Backspace', 'o', 'w']);
    expect(withBackspace.matched).toEqual(['snow']);
    const withEscape = feed(['s', 'n', 'Escape', 'o', 'w']);
    expect(withEscape.matched).toEqual([]);
  });
});

describe('AmbientStore 通用 15 节日掉落引擎与跨窗持久化同步', () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('默认关闭氛围特效，仅纯净监听模式静音停机，不因 OS reduced-motion 静默关闭，预览任意 15 节日不篡改设置', () => {
    const store = new AmbientStore({
      nowProvider: () => new Date(2026, 11, 25, 10, 0),
      rng: createSeededRng(101),
    });

    expect(store.effect).toBe('off');
    expect(store.intensity).toBe('balanced');
    expect(store.festiveEasterEggsEnabled).toBe(true);
    expect(store.activeFestival).toBe('christmas');
    expect(store.isCanvasActive(false, false)).toBe(false);

    store.setEffect('snowfall');
    expect(store.isCanvasActive(false, false)).toBe(true);
    expect(store.isEffectivelySuppressed(true, false)).toBe(true);
    expect(store.isCanvasActive(true, false)).toBe(false);
    // 效果优先策略：即使 OS 上报 reducedMotion，用户主动开启的常驻氛围也不静默关闭。
    expect(store.isEffectivelySuppressed(false, true)).toBe(false);
    expect(store.isCanvasActive(false, true)).toBe(true);

    store.setFestiveEasterEggsEnabled(false);
    expect(store.activeFestival).toBeNull();
    for (const festivalId of ALL_FESTIVAL_IDS) {
      store.setPreviewFestivalOverride(festivalId);
      expect(store.activeFestival).toBe(festivalId);
      expect(dropKindsForFestival(festivalId).length).toBeGreaterThan(0);
    }
    expect(store.festiveEasterEggsEnabled).toBe(false);

    store.destroy();
  });

  it('通用节日掉落支持全部 15 个节日造型、点击拆开触发节日配色爆破与米娅开心回调，落地自动回收', () => {
    vi.useFakeTimers();
    const validKinds = new Set<FallingDropKind>([
      'gift',
      'red-packet',
      'lantern',
      'zongzi',
      'mooncake',
      'candy',
      'pumpkin',
      'heart',
      'bubble',
      'firework-tag',
    ]);
    const openedEvents: Array<{
      festivalId: FestivalId;
      kind: FallingDropKind;
      quoteIndex: number;
      triggerMascotHappy: boolean;
    }> = [];

    const store = new AmbientStore({
      nowProvider: () => new Date(2026, 5, 19, 12, 0), // 2026 端午节
      rng: createSeededRng(202),
      onDropOpened: (res) => openedEvents.push(res),
    });

    expect(store.activeFestival).toBe('dragon-boat');

    // 不传参数时按当前活跃节日（端午）飘落粽子
    const zongziDrops = store.triggerFestivalDropShower();
    expect(zongziDrops).toHaveLength(5);
    expect(zongziDrops.every((d) => d.festivalId === 'dragon-boat' && d.kind === 'zongzi')).toBe(
      true,
    );

    const firstZongzi = zongziDrops[0];
    const openedZongzi = store.openFallingDrop(firstZongzi.id, 320, 240);
    expect(openedZongzi).not.toBeNull();
    expect(openedZongzi?.festivalId).toBe('dragon-boat');
    expect(openedZongzi?.kind).toBe('zongzi');
    expect(openedZongzi?.triggerMascotHappy).toBe(true);
    expect(store.openedDropCount).toBe(1);
    expect(store.pendingBurst).toMatchObject({
      x: 320,
      y: 240,
      variant: 'festival',
      festival: 'dragon-boat',
    });

    // 重复点击同一掉落物安全返回 null
    expect(store.openFallingDrop(firstZongzi.id, 320, 240)).toBeNull();

    // 消费待播爆破后清空
    const consumed = store.consumePendingBurst(store.pendingBurst?.seq);
    expect(consumed?.festival).toBe('dragon-boat');
    expect(store.pendingBurst).toBeNull();

    // 验证春节红包、中秋月饼、万圣节南瓜、圣诞礼物等语义入口与合法类型
    store.clearFallingDrops();
    const cnyDrops = store.triggerFestivalDropShower('spring-festival');
    expect(cnyDrops.some((d) => d.kind === 'red-packet')).toBe(true);
    expect(cnyDrops.every((d) => validKinds.has(d.kind))).toBe(true);

    store.clearFallingDrops();
    const mooncakeDrops = store.triggerFestivalDropShower('mid-autumn');
    expect(mooncakeDrops.some((d) => d.kind === 'mooncake')).toBe(true);

    store.clearFallingDrops();
    const pumpkinDrops = store.triggerFestivalDropShower('halloween');
    expect(pumpkinDrops.some((d) => d.kind === 'pumpkin')).toBe(true);

    store.clearFallingDrops();
    const xmasDrops = store.triggerChristmasGiftShower();
    expect(xmasDrops).toHaveLength(5);
    expect(xmasDrops.every((d) => d.festivalId === 'christmas')).toBe(true);
    const openedXmas = store.openFallingDrop(xmasDrops[0].id, 600, 300);
    expect(openedXmas?.festivalId).toBe('christmas');
    expect(store.pendingBurst).toMatchObject({
      variant: 'gift',
      festival: 'christmas',
    });
    expect(openedEvents).toHaveLength(2);

    // 其余未点击掉落物在落地后自动回收
    vi.advanceTimersByTime(12_000);
    expect(store.fallingDrops).toHaveLength(0);

    store.destroy();
  });

  it('通过 ThemeStore 单一归口读写 VisualPreferencesDto 并跨窗口同步', async () => {
    const transport = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const themeMain = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    const themePopover = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    const ambientMain = new AmbientStore({ themeStore: themeMain, rng: createSeededRng(303) });
    const ambientPopover = new AmbientStore({
      themeStore: themePopover,
      rng: createSeededRng(304),
    });

    await themeMain.attachTransport(transport);
    await themePopover.attachTransport(transport);

    ambientMain.setEffect('starlight-aurora');
    ambientMain.setIntensity('vivid');
    ambientMain.setFestiveEasterEggsEnabled(false);

    await Promise.resolve();
    await Promise.resolve();

    expect(themePopover.ambientEffect).toBe('starlight-aurora');
    expect(themePopover.ambientEffectIntensity).toBe('vivid');
    expect(themePopover.festiveEasterEggsEnabled).toBe(false);
    expect(ambientPopover.effect).toBe('starlight-aurora');
    expect(ambientPopover.intensity).toBe('vivid');
    expect(ambientPopover.festiveEasterEggsEnabled).toBe(false);

    const input = document.createElement('input');
    for (const ch of 'snow') {
      ambientMain.handleGlobalKeydown({ key: ch, target: input } as unknown as KeyboardEvent);
    }
    expect(ambientMain.effect).toBe('starlight-aurora');

    for (const ch of 'xmas') {
      ambientMain.handleGlobalKeydown({
        key: ch,
        target: document.body,
      } as unknown as KeyboardEvent);
    }
    // 剧场类口令（xmas）仅放映一次性圣诞剧场并投放礼盒，绝不篡改用户已开启的 Layer A 常驻背景模式。
    expect(ambientMain.effect).toBe('starlight-aurora');
    expect(ambientMain.activeShow?.showId).toBe('christmas');
    expect(ambientMain.fallingDrops).toHaveLength(5);

    ambientMain.destroy();
    ambientPopover.destroy();
    themeMain.destroy();
    themePopover.destroy();
  });
});
