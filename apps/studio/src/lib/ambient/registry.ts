import { festiveSubtlePlugin } from './modes/festive-subtle';
import { sakuraPetalsPlugin } from './modes/sakura-petals';
import { snowfallPlugin } from './modes/snowfall';
import { soundwaveFirefliesPlugin } from './modes/soundwave-fireflies';
import { starlightAuroraPlugin } from './modes/starlight-aurora';
import type { AmbientEffectMode, AmbientModePlugin } from './types';

/**
 * 可插拔常驻氛围背景模式注册表：
 * 新增常驻模式只需实现 `AmbientModePlugin` 并在此调用一次 `register`。
 */
export class AmbientModeRegistry {
  private readonly plugins = new Map<AmbientEffectMode, AmbientModePlugin>();

  register(plugin: AmbientModePlugin): this {
    this.plugins.set(plugin.id, plugin);
    return this;
  }

  get(id: AmbientEffectMode): AmbientModePlugin | null {
    return this.plugins.get(id) ?? null;
  }

  has(id: AmbientEffectMode): boolean {
    return this.plugins.has(id);
  }

  list(): readonly AmbientModePlugin[] {
    return [...this.plugins.values()];
  }

  ids(): readonly AmbientEffectMode[] {
    return [...this.plugins.keys()];
  }
}

export const ambientModeRegistry = new AmbientModeRegistry()
  .register(snowfallPlugin)
  .register(sakuraPetalsPlugin)
  .register(starlightAuroraPlugin)
  .register(soundwaveFirefliesPlugin)
  .register(festiveSubtlePlugin);
