import type { Component } from 'svelte';
import type { MascotExpression, MascotPersonaId } from './types';

export type SettingsMascotCharacterComponent = Component<{
  persona: MascotPersonaId;
  expression: MascotExpression;
  customAvatar?: string | null;
  vuLevel?: number;
  audioReactive?: boolean;
  tapped?: boolean;
  ariaLabel?: string;
}>;

class DesktopSettingsChunkCache {
  AmbientEffectsCard = $state.raw<Component | null>(null);
  MascotCharacter = $state.raw<SettingsMascotCharacterComponent | null>(null);
  private pending: Promise<void> | null = null;

  preload(): Promise<void> {
    if (__MM3A_MOBILE_BUILD__) return Promise.resolve();
    if (this.AmbientEffectsCard && this.MascotCharacter) return Promise.resolve();
    if (!this.pending) {
      this.pending = Promise.all([
        this.AmbientEffectsCard
          ? Promise.resolve()
          : import('../components/AmbientEffectsCard.svelte').then((mod) => {
              this.AmbientEffectsCard = mod.default;
            }),
        this.MascotCharacter
          ? Promise.resolve()
          : import('../components/mascot/MascotCharacter.svelte').then((mod) => {
              this.MascotCharacter = mod.default;
            }),
      ])
        .then(() => undefined)
        .catch((err) => {
          this.pending = null;
          throw err;
        });
    }
    return this.pending;
  }
}

/**
 * 桌面端设置页懒加载组件共享缓存：由 `App.svelte` 空闲期预加载，
 * 切入 `SettingsView` 时同步命中，消除动态 `import()` 引发的二次排版瀑布。
 */
export const desktopSettingsChunks = new DesktopSettingsChunkCache();
