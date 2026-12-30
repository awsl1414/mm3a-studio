import { afterEach, describe, expect, it, vi } from 'vitest';
import { AmbientModeRegistry, ambientModeRegistry } from '../ambient';
import {
  createAmbientEngineState,
  createAmbientSpriteAtlas,
  getActiveTheaterSnapshot,
  hasActiveRenderWork,
  isTheaterActive,
  launchTheaterShow,
  reconfigureAmbientEngine,
  renderAmbientFrame,
  stepAmbientEngine,
  stopTheaterShow,
  triggerTheaterPropBurst,
} from '../ambient-effects-engine';
import { ALL_FESTIVAL_IDS } from '../easter-eggs';
import {
  createEmptyTheaterStage,
  EasterEggDirector,
  EasterEggShowRegistry,
  easterEggShowRegistry,
  getPropArtwork,
  PROP_ARTWORK_CATALOG,
  type PropArtworkId,
  type ShowId,
} from '../easter-eggs/index';
import { AmbientStore } from '../stores/ambient.svelte';
import type { FestivalId } from '../types';

function createSeededRng(seed = 1337): () => number {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return state / 0x1_0000_0000;
  };
}

function createTrackedCanvas2dContext() {
  const gradientStub = { addColorStop: vi.fn() };
  const ctx = {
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
    rect: vi.fn(),
    fill: vi.fn(),
    stroke: vi.fn(),
    fillRect: vi.fn(),
    fillText: vi.fn(),
    setLineDash: vi.fn(),
    drawImage: vi.fn(),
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
  };
  return ctx as unknown as CanvasRenderingContext2D & {
    drawImage: ReturnType<typeof vi.fn>;
    createLinearGradient: ReturnType<typeof vi.fn>;
    createRadialGradient: ReturnType<typeof vi.fn>;
    fillText: ReturnType<typeof vi.fn>;
  };
}

describe('双层插件化注册表架构（AmbientModeRegistry × EasterEggShowRegistry）', () => {
  it('Layer A 注册全部 5 个常驻氛围插件且支持 1 行扩展新模式', () => {
    expect([...ambientModeRegistry.ids()].sort()).toEqual([
      'festive-seasonal',
      'sakura-petals',
      'snowfall',
      'soundwave-fireflies',
      'starlight-aurora',
    ]);

    const isolated = new AmbientModeRegistry();
    const basePlugin = ambientModeRegistry.get('snowfall');
    expect(basePlugin).not.toBeNull();
    if (basePlugin) {
      isolated.register(basePlugin);
      expect(isolated.has('snowfall')).toBe(true);
      expect(isolated.list()).toHaveLength(1);
    }
  });

  it('Layer B 注册全部 15 个节日专属剧场与 2 个互动剧场，且每个节日拥有独立专属道具美术（零通用复用）', () => {
    expect(easterEggShowRegistry.listFestivals()).toHaveLength(15);
    for (const festivalId of ALL_FESTIVAL_IDS) {
      const plugin = easterEggShowRegistry.getFestival(festivalId);
      expect(plugin, `缺少节日剧场插件: ${festivalId}`).not.toBeNull();
      expect(plugin?.propPool.length ?? 0).toBeGreaterThanOrEqual(1);
      expect(plugin?.durationSec).toBeGreaterThanOrEqual(10);
      expect(plugin?.durationSec).toBeLessThanOrEqual(14);
    }
    expect(easterEggShowRegistry.has('overdrive')).toBe(true);
    expect(easterEggShowRegistry.has('badge-ripple')).toBe(true);

    // 验证 15 个节日之间的道具艺术 ID 互不重复复用，且每项在矢量艺术库中均有完整定义
    const artworkOwnerByFestival = new Map<PropArtworkId, FestivalId>();
    const usedTrajectories = new Set<string>();
    for (const festivalId of ALL_FESTIVAL_IDS) {
      const plugin = easterEggShowRegistry.getFestival(festivalId);
      if (!plugin) continue;
      for (const spec of plugin.propPool) {
        expect(
          artworkOwnerByFestival.has(spec.artworkId),
          `道具美术 ${spec.artworkId} 被多个节日复用`,
        ).toBe(false);
        artworkOwnerByFestival.set(spec.artworkId, festivalId);
        usedTrajectories.add(spec.trajectory);

        const art = getPropArtwork(spec.artworkId);
        expect(art).toBeDefined();
        expect(art.shapes.length).toBeGreaterThanOrEqual(3);
      }
    }
    expect(Object.keys(PROP_ARTWORK_CATALOG).length).toBeGreaterThanOrEqual(20);
    // 全部 6 种物理轨迹均有真实节日消费
    expect([...usedTrajectories].sort()).toEqual([
      'fall-drift',
      'float-sway',
      'glide-arc',
      'orbit-spin',
      'rise-up',
      'zigzag-dart',
    ]);

    // 1 行注册扩展能力验证
    const customRegistry = new EasterEggShowRegistry();
    const sample = easterEggShowRegistry.get('mid-autumn');
    if (sample) {
      customRegistry.register(sample);
      expect(customRegistry.has('mid-autumn')).toBe(true);
    }
  });
});

describe('EasterEggDirector 三幕有限生命周期与 0 逐帧渐变/文字 GPU 门禁', () => {
  it('完整推进 开幕 → 高潮 → 谢幕 → 自动清零（0% GPU），不干扰 Layer A 常驻配置', () => {
    const rng = createSeededRng(2026);
    const state = createAmbientEngineState(
      {
        effect: 'off',
        intensity: 'balanced',
        scheme: 'dark',
        festival: null,
        width: 1200,
        height: 760,
      },
      rng,
    );

    expect(hasActiveRenderWork(state)).toBe(false);
    expect(launchTheaterShow(state, 'spring-festival', rng)).toBe(true);
    expect(isTheaterActive(state)).toBe(true);
    expect(hasActiveRenderWork(state)).toBe(true);
    expect(state.config.effect).toBe('off');

    const observedActs = new Set<string>();
    const stepDt = 0.05;
    for (let i = 0; i < 270; i++) {
      stepAmbientEngine(state, { dtSec: stepDt }, rng);
      const snap = getActiveTheaterSnapshot(state);
      if (snap) observedActs.add(snap.act);
    }

    expect(observedActs.has('opening')).toBe(true);
    expect(observedActs.has('climax')).toBe(true);
    expect(observedActs.has('finale')).toBe(true);

    // 超过 12.5s 后必须完全停机、清空剧场所有粒子与烟花弹，恢复 0 RAF / 0% GPU
    expect(isTheaterActive(state)).toBe(false);
    expect(state.theater.particles).toHaveLength(0);
    expect(state.theater.shells).toHaveLength(0);
    expect(state.theater.ripples).toHaveLength(0);
    expect(state.theater.beams).toHaveLength(0);
    expect(hasActiveRenderWork(state)).toBe(false);
  });

  it('reconfigureAmbientEngine 切换常驻模式时不打断正在放映的 Layer B 剧场，stopTheaterShow 也不影响 Layer A', () => {
    const rng = createSeededRng(99);
    const state = createAmbientEngineState(
      {
        effect: 'snowfall',
        intensity: 'balanced',
        scheme: 'dark',
        festival: null,
        width: 1200,
        height: 760,
      },
      rng,
    );
    launchTheaterShow(state, 'mid-autumn', rng);
    reconfigureAmbientEngine(
      state,
      {
        effect: 'sakura-petals',
        intensity: 'subtle',
        scheme: 'light',
        festival: null,
        width: 1200,
        height: 760,
      },
      rng,
    );
    expect(state.config.effect).toBe('sakura-petals');
    expect(isTheaterActive(state)).toBe(true);
    expect(state.theater.showId).toBe('mid-autumn');

    stopTheaterShow(state);
    expect(isTheaterActive(state)).toBe(false);
    expect(state.config.effect).toBe('sakura-petals');
    expect(state.particles.length).toBeGreaterThan(0);
  });

  it('全部 15 个节日剧场 + overdrive + badge-ripple 经 Sprite Atlas 预烘焙后连续渲染 0 次逐帧渐变与 fillText', () => {
    const allShowIds: readonly ShowId[] = [...ALL_FESTIVAL_IDS, 'overdrive', 'badge-ripple'];
    const atlasCtx = createTrackedCanvas2dContext();
    const atlasSurface = {
      width: 1024,
      height: 768,
      getContext: () => atlasCtx,
    };

    for (const showId of allShowIds) {
      const rng = createSeededRng(500);
      const state = createAmbientEngineState(
        {
          effect: 'off',
          intensity: 'balanced',
          scheme: 'dark',
          festival: null,
          width: 1200,
          height: 760,
        },
        rng,
      );

      expect(launchTheaterShow(state, showId, rng)).toBe(true);
      triggerTheaterPropBurst(state, showId, 520, 320, rng);

      const atlas = createAmbientSpriteAtlas(state, 2, () => atlasSurface);
      expect(atlas).not.toBeNull();
      expect(atlas?.bakedCount ?? 0).toBeGreaterThan(0);

      const displayCtx = createTrackedCanvas2dContext();
      // 首帧热身
      renderAmbientFrame(displayCtx, state, 2, atlas);
      displayCtx.drawImage.mockClear();
      displayCtx.createLinearGradient.mockClear();
      displayCtx.createRadialGradient.mockClear();
      displayCtx.fillText.mockClear();

      for (let f = 0; f < 8; f++) {
        stepAmbientEngine(state, { dtSec: 0.04 }, rng);
        renderAmbientFrame(displayCtx, state, 2, atlas);
      }

      expect(
        displayCtx.createLinearGradient,
        `剧场 ${showId} 渲染循环中不应调用 createLinearGradient`,
      ).not.toHaveBeenCalled();
      expect(
        displayCtx.createRadialGradient,
        `剧场 ${showId} 渲染循环中不应调用 createRadialGradient`,
      ).not.toHaveBeenCalled();
      expect(
        displayCtx.fillText,
        `剧场 ${showId} 渲染循环中不应调用 fillText`,
      ).not.toHaveBeenCalled();
    }
  });

  it('overdrive（2.2s）与 badge-ripple（3.5s）精确按自身时长自动完结归零', () => {
    const director = new EasterEggDirector(easterEggShowRegistry);
    for (const [showId, expectedDuration] of [
      ['overdrive', 2.2],
      ['badge-ripple', 3.5],
    ] as const) {
      const stage = createEmptyTheaterStage();
      const rng = createSeededRng(77);
      const plugin = director.startShow(stage, showId, {
        width: 1200,
        height: 760,
        scheme: 'dark',
        rng,
      });
      expect(plugin?.durationSec).toBe(expectedDuration);
      expect(director.isActive(stage)).toBe(true);

      const steps = Math.ceil((expectedDuration + 0.2) / 0.05);
      for (let i = 0; i < steps; i++) {
        director.step(stage, { width: 1200, height: 760, scheme: 'dark', rng }, 0.05);
      }
      expect(director.isActive(stage)).toBe(false);
    }
  });
});

describe('AmbientStore 常驻/剧场严格隔离、10 口令分类与自然日首访自动放映', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('放映任意节日剧场或键入 7 个剧场口令绝不改变用户 Layer A 常驻 effect 设置', () => {
    const store = new AmbientStore({
      nowProvider: () => new Date(2026, 8, 25, 20, 0), // 2026 中秋
      rng: createSeededRng(808),
    });

    store.setEffect('snowfall');
    expect(store.effect).toBe('snowfall');

    // 7 个剧场口令均仅启动 Layer B 一次性剧场，Layer A 严格保持 snowfall
    const theaterKeywords = [
      'xmas',
      'gift',
      'firework',
      'lantern',
      'moon',
      '1024',
      'bubble',
    ] as const;
    for (const kw of theaterKeywords) {
      store.handleSecretKeyword(kw);
      expect(store.effect, `剧场口令 ${kw} 不得改写常驻 effect`).toBe('snowfall');
      expect(store.activeShow).not.toBeNull();
    }

    // 3 个常驻口令切换 Layer A 常驻氛围
    store.handleSecretKeyword('aurora');
    expect(store.effect).toBe('starlight-aurora');
    store.handleSecretKeyword('sakura');
    expect(store.effect).toBe('sakura-petals');
    store.handleSecretKeyword('snow');
    expect(store.effect).toBe('snowfall');

    // 手动停止剧场仅清理 Layer B，不影响 Layer A
    store.stopActiveShow();
    expect(store.activeShow).toBeNull();
    expect(store.fallingDrops).toHaveLength(0);
    expect(store.effect).toBe('snowfall');

    store.destroy();
  });

  it('自然日首访自动放映同一天仅触发 1 次，跨日重新触发，且绝不改写常驻 effect', () => {
    const midAutumnDay = new Date(2026, 8, 25, 19, 0);
    const store = new AmbientStore({
      nowProvider: () => midAutumnDay,
      rng: createSeededRng(909),
    });

    expect(store.effect).toBe('off');
    expect(store.maybeAutoTriggerTodayFestival(midAutumnDay)).toBe(true);
    expect(store.activeShow?.showId).toBe('mid-autumn');
    expect(store.effect).toBe('off');

    // 同日二次进入不再重复放映
    expect(store.maybeAutoTriggerTodayFestival(midAutumnDay)).toBe(false);

    // 跨日到国庆节自动放映 1 次
    const nationalDay = new Date(2026, 9, 1, 10, 0);
    expect(store.maybeAutoTriggerTodayFestival(nationalDay)).toBe(true);
    expect(store.activeShow?.showId).toBe('national-day');
    expect(store.effect).toBe('off');

    store.destroy();
  });

  it('点击节日道具与触发 overdrive/badge-ripple 均正确弹出非阻塞纪念卡并自动回收', () => {
    vi.useFakeTimers();
    const store = new AmbientStore({
      nowProvider: () => new Date(2026, 3, 1, 10, 0), // 愚人节
      rng: createSeededRng(1001),
    });

    const props = store.launchFestivalShow('april-fools', { propCount: 3 });
    expect(props).toHaveLength(3);
    expect(props[0]?.artworkId).toBe('flat-calibration-cube');
    expect(props[0]?.wobbleSnap).toBe(true);

    const opened = store.openFallingDrop(props[0].id, 420, 260);
    expect(opened?.artworkId).toBe('flat-calibration-cube');
    expect(store.commemorativeCard?.source).toBe('prop');
    expect(store.commemorativeCard?.festivalId).toBe('april-fools');

    vi.advanceTimersByTime(6_000);
    expect(store.commemorativeCard).toBeNull();

    // triggerCelebrationBurst(..., 'overdrive') 自动联动 2.2s Overdrive 全息剧场
    store.triggerCelebrationBurst(undefined, undefined, 'overdrive');
    expect(store.activeShow?.showId).toBe('overdrive');
    expect(store.commemorativeCard?.source).toBe('overdrive');

    store.dismissCommemorativeCard();
    expect(store.commemorativeCard).toBeNull();

    store.destroy();
  });
});
