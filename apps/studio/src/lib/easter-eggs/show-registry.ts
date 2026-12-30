import type { FestivalId } from '../types';
import {
  christmasShow,
  day1024Show,
  halloweenShow,
  nationalDayShow,
  newYearShow,
} from './shows/festivals-modern';
import {
  aprilFoolsShow,
  childrensDayShow,
  day520Show,
  laborDayShow,
  valentinesShow,
} from './shows/festivals-romantic-seasonal';
import {
  dragonBoatShow,
  lanternFestivalShow,
  midAutumnShow,
  qixiShow,
  springFestivalShow,
} from './shows/festivals-traditional';
import { badgeRippleShow, overdriveShow } from './shows/interactive-eggs';
import type { EasterEggShowPlugin, ShowId } from './types';

/**
 * 可插拔一次性彩蛋剧场注册表：
 * 新增第 16 个节日或任意新互动彩蛋仅需新增 1 个插件模块并在此增加 1 行 `.register(...)`。
 */
export class EasterEggShowRegistry {
  private readonly plugins = new Map<ShowId, EasterEggShowPlugin>();

  register(plugin: EasterEggShowPlugin): this {
    this.plugins.set(plugin.id, plugin);
    return this;
  }

  get(id: ShowId): EasterEggShowPlugin | null {
    return this.plugins.get(id) ?? null;
  }

  has(id: ShowId): boolean {
    return this.plugins.has(id);
  }

  list(): readonly EasterEggShowPlugin[] {
    return [...this.plugins.values()];
  }

  listFestivals(): readonly EasterEggShowPlugin[] {
    return [...this.plugins.values()].filter((p) => p.category === 'festival');
  }

  getFestival(id: FestivalId): EasterEggShowPlugin | null {
    const plugin = this.plugins.get(id);
    return plugin && plugin.category === 'festival' ? plugin : null;
  }

  ids(): readonly ShowId[] {
    return [...this.plugins.keys()];
  }
}

export const easterEggShowRegistry = new EasterEggShowRegistry()
  // 传统佳节（5）
  .register(springFestivalShow)
  .register(lanternFestivalShow)
  .register(midAutumnShow)
  .register(qixiShow)
  .register(dragonBoatShow)
  // 现代庆典（5）
  .register(christmasShow)
  .register(halloweenShow)
  .register(newYearShow)
  .register(nationalDayShow)
  .register(day1024Show)
  // 浪漫与季节限定（5）
  .register(valentinesShow)
  .register(day520Show)
  .register(aprilFoolsShow)
  .register(laborDayShow)
  .register(childrensDayShow)
  // 非节日互动彩蛋（2）
  .register(overdriveShow)
  .register(badgeRippleShow);
