import { readBootHint, writeBootHint } from '../boot-hint';
import {
  inferInitialPlatformOs,
  isTauriRuntime,
  normalizeCommandError,
  type StudioTransport,
} from '../transport';
import {
  type ActionNotice,
  type GlassIntensity,
  type GlassSurfaceMode,
  isValidHexColor,
  type LiquidGlassApplyRequest,
  type LiquidGlassCapabilitiesDto,
  type ThemeBaseScheme,
} from '../types';
import type { LogsStore } from './logs.svelte';

export const GLASS_MODES: readonly GlassSurfaceMode[] = ['off', 'frosted', 'liquid'];
export const GLASS_INTENSITIES: readonly GlassIntensity[] = ['subtle', 'balanced', 'vivid'];

export const DEFAULT_GLASS_MODE: GlassSurfaceMode = 'liquid';
export const DEFAULT_GLASS_INTENSITY: GlassIntensity = 'balanced';
export const DEFAULT_POPOVER_CORNER_RADIUS_PX = 26;
const THEME_SYNC_DEBOUNCE_MS = 40;

export const DEFAULT_WEB_GLASS_CAPABILITIES: Readonly<LiquidGlassCapabilitiesDto> = {
  nativeSupported: false,
  active: false,
  backend: 'web-liquid-glass',
  platform: 'web',
};

/**
 * 首帧初始玻璃能力种子：macOS 原生宿主在 setup 阶段即已施加 `NSGlassEffectView`，
 * 直接以激活态初始化避免首帧 `data-native-glass` 经历 `0 -> 1` 突透闪烁；
 * 宿主能力探测返回后以权威真值覆盖（不支持时自然降级为 `web-liquid-glass`）。
 */
function createInitialGlassCapabilities(): LiquidGlassCapabilitiesDto {
  if (isTauriRuntime() && inferInitialPlatformOs() === 'macos') {
    return {
      nativeSupported: true,
      active: true,
      backend: 'macos-ns-glass-effect',
      platform: 'macos',
    };
  }
  return { ...DEFAULT_WEB_GLASS_CAPABILITIES };
}

export interface GlassThemeContext {
  colorScheme: ThemeBaseScheme;
  tintHex: string | null;
  followSystem?: boolean;
}

export function isGlassSurfaceMode(value: unknown): value is GlassSurfaceMode {
  return value === 'off' || value === 'frosted' || value === 'liquid';
}

export function isGlassIntensity(value: unknown): value is GlassIntensity {
  return value === 'subtle' || value === 'balanced' || value === 'vivid';
}

function inferDocumentThemeContext(): GlassThemeContext {
  if (typeof document === 'undefined') {
    return { colorScheme: 'light', tintHex: null };
  }
  const root = document.documentElement;
  const isDark =
    root.dataset.scheme === 'dark'
      ? true
      : root.dataset.scheme === 'light'
        ? false
        : root.style.colorScheme === 'dark' || root.classList.contains('dark');
  const rawBg = root.style.getPropertyValue('--color-studio-bg').trim();
  return {
    colorScheme: isDark ? 'dark' : 'light',
    tintHex: isValidHexColor(rawBg) ? rawBg.toLowerCase() : null,
  };
}

function requestSignature(req: LiquidGlassApplyRequest): string {
  return [
    req.enabled ? '1' : '0',
    req.mode,
    req.intensity ?? '',
    req.colorScheme ?? '',
    req.tintHex ?? '',
    String(req.cornerRadius ?? ''),
    req.followSystem ? '1' : '0',
  ].join('|');
}

export class GlassStore {
  mode = $state<GlassSurfaceMode>(DEFAULT_GLASS_MODE);
  intensity = $state<GlassIntensity>(DEFAULT_GLASS_INTENSITY);
  capabilities = $state<LiquidGlassCapabilitiesDto>(createInitialGlassCapabilities());
  nativeSyncError = $state<string | null>(null);

  private transport: StudioTransport | null = null;
  private isPrimaryWindow = true;
  private syncGeneration = 0;
  private applySeq = 0;
  private lastBootHintSignature: string | null = null;
  private themeObserver: MutationObserver | null = null;
  private debounceTimer: ReturnType<typeof setTimeout> | null = null;
  private lastSyncedSignature: string | null = null;
  private readonly logs: LogsStore;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly getThemeContext?: () => GlassThemeContext;
  private readonly onPreferencesChanged?: (
    mode: GlassSurfaceMode,
    intensity: GlassIntensity,
  ) => void;

  constructor(options: {
    logs: LogsStore;
    onNotice?: (notice: ActionNotice) => void;
    getThemeContext?: () => GlassThemeContext;
    onPreferencesChanged?: (mode: GlassSurfaceMode, intensity: GlassIntensity) => void;
  }) {
    this.logs = options.logs;
    this.onNotice = options.onNotice;
    this.getThemeContext = options.getThemeContext;
    this.onPreferencesChanged = options.onPreferencesChanged;
  }

  private resolveThemeContext(): GlassThemeContext {
    if (this.getThemeContext) {
      const ctx = this.getThemeContext();
      return {
        colorScheme: ctx.colorScheme === 'light' ? 'light' : 'dark',
        tintHex: ctx.tintHex && isValidHexColor(ctx.tintHex) ? ctx.tintHex.toLowerCase() : null,
        followSystem: Boolean(ctx.followSystem),
      };
    }
    return {
      ...inferDocumentThemeContext(),
      followSystem: false,
    };
  }

  private buildApplyRequest(): LiquidGlassApplyRequest {
    const themeCtx = this.resolveThemeContext();
    return {
      enabled: this.mode !== 'off',
      mode: this.mode,
      intensity: this.intensity,
      colorScheme: themeCtx.colorScheme,
      tintHex: themeCtx.tintHex,
      cornerRadius: DEFAULT_POPOVER_CORNER_RADIUS_PX,
      followSystem: Boolean(themeCtx.followSystem),
    };
  }

  private clearPendingDebounce(): void {
    if (this.debounceTimer !== null) {
      clearTimeout(this.debounceTimer);
      this.debounceTimer = null;
    }
  }

  private scheduleDebouncedNativeSync(delayMs = THEME_SYNC_DEBOUNCE_MS): void {
    if (!this.capabilities.nativeSupported || !this.transport?.applyWindowLiquidGlass) return;
    this.clearPendingDebounce();
    this.debounceTimer = setTimeout(() => {
      this.debounceTimer = null;
      void this.syncNativeWindowGlass();
    }, delayMs);
  }

  private attachThemeObserver(): void {
    if (
      typeof document === 'undefined' ||
      typeof MutationObserver === 'undefined' ||
      this.themeObserver !== null
    ) {
      return;
    }
    this.themeObserver = new MutationObserver(() => {
      if (!this.capabilities.nativeSupported || !this.isPrimaryWindow) return;
      const nextSig = requestSignature(this.buildApplyRequest());
      if (nextSig !== this.lastSyncedSignature) {
        this.scheduleDebouncedNativeSync();
      }
    });
    this.themeObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['data-theme', 'data-scheme', 'class', 'style'],
    });
  }

  private writeGlassBootHintIfChanged(): void {
    const nextSig = `${this.mode}|${this.intensity}`;
    if (nextSig === this.lastBootHintSignature) return;
    this.lastBootHintSignature = nextSig;
    writeBootHint({ glassMode: this.mode, glassIntensity: this.intensity });
  }

  applyDocumentAttributes(): void {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    if (root.dataset.glass !== this.mode) {
      root.dataset.glass = this.mode;
    }
    if (root.dataset.glassIntensity !== this.intensity) {
      root.dataset.glassIntensity = this.intensity;
    }
    const nextNative =
      this.capabilities.nativeSupported && this.capabilities.active && this.mode !== 'off'
        ? '1'
        : '0';
    if (root.dataset.nativeGlass !== nextNative) {
      root.dataset.nativeGlass = nextNative;
    }
  }

  /** 首帧冷启防闪烁读取（唯一键 `mm3a-studio:boot-hint`），宿主快照返回后由 L1 权威覆盖。 */
  hydrateFromStorage(): void {
    const hint = readBootHint();
    this.mode = hint?.glassMode ?? DEFAULT_GLASS_MODE;
    this.intensity = hint?.glassIntensity ?? DEFAULT_GLASS_INTENSITY;
    this.lastBootHintSignature = hint ? `${this.mode}|${this.intensity}` : null;
    if (!this.transport) {
      this.capabilities = createInitialGlassCapabilities();
    }
    this.applyDocumentAttributes();
  }

  /** 从宿主 `VisualPreferencesDto` 权威同步材质模式与透光强度（跨窗实时同步，不触发写回循环）。 */
  applyFromPreferences(mode: GlassSurfaceMode, intensity: GlassIntensity): void {
    const nextMode = isGlassSurfaceMode(mode) ? mode : DEFAULT_GLASS_MODE;
    const nextIntensity = isGlassIntensity(intensity) ? intensity : DEFAULT_GLASS_INTENSITY;
    const changed = this.mode !== nextMode || this.intensity !== nextIntensity;
    if (changed) {
      this.mode = nextMode;
      this.intensity = nextIntensity;
    }
    this.writeGlassBootHintIfChanged();
    this.applyDocumentAttributes();
    if (changed && this.capabilities.nativeSupported) {
      void this.refreshNativeCapabilities();
    }
  }

  async attachTransport(
    transport: StudioTransport,
    options?: { isPrimaryWindow?: boolean },
  ): Promise<void> {
    const gen = ++this.syncGeneration;
    this.applySeq += 1;
    this.clearPendingDebounce();
    this.lastSyncedSignature = null;
    this.isPrimaryWindow = options?.isPrimaryWindow ?? true;
    this.transport = transport;
    this.nativeSyncError = null;
    this.attachThemeObserver();

    if (!transport.getLiquidGlassCapabilities) {
      this.capabilities = { ...DEFAULT_WEB_GLASS_CAPABILITIES };
      this.applyDocumentAttributes();
      return;
    }

    // 浏览器预览下直接返回 Web 光学引擎，避免触发无原生宿主的无意义报错。
    if (!isTauriRuntime() && !transport.isPreview) {
      this.capabilities = { ...DEFAULT_WEB_GLASS_CAPABILITIES };
      this.applyDocumentAttributes();
      return;
    }

    try {
      const caps = await transport.getLiquidGlassCapabilities();
      if (gen !== this.syncGeneration) return;
      this.capabilities = caps;
      this.applyDocumentAttributes();
      if (caps.nativeSupported) {
        const req = this.buildApplyRequest();
        const matchesHostDefaultStartup =
          isTauriRuntime() &&
          caps.active &&
          req.enabled &&
          req.mode === DEFAULT_GLASS_MODE &&
          req.intensity === DEFAULT_GLASS_INTENSITY &&
          Boolean(req.followSystem);
        if (!this.isPrimaryWindow || matchesHostDefaultStartup) {
          this.lastSyncedSignature = requestSignature(req);
        } else {
          await this.syncNativeWindowGlass(true);
        }
      }
    } catch (err) {
      if (gen !== this.syncGeneration) return;
      const normalized = normalizeCommandError(err);
      this.nativeSyncError = normalized.message;
      this.capabilities = { ...DEFAULT_WEB_GLASS_CAPABILITIES };
      this.applyDocumentAttributes();
      this.logs.push(
        'WARN',
        'GLASS',
        `getLiquidGlassCapabilities fallback to web-liquid-glass: ${normalized.message}`,
      );
    }
  }

  setMode(next: GlassSurfaceMode): void {
    if (this.mode === next) return;
    this.mode = next;
    this.writeGlassBootHintIfChanged();
    this.applyDocumentAttributes();
    this.onPreferencesChanged?.(this.mode, this.intensity);
    this.onNotice?.({ kind: 'glass_mode_changed', mode: next });
    if (this.capabilities.nativeSupported) {
      this.clearPendingDebounce();
      void this.syncNativeWindowGlass();
    }
  }

  setIntensity(next: GlassIntensity): void {
    if (this.intensity === next) return;
    this.intensity = next;
    this.writeGlassBootHintIfChanged();
    this.applyDocumentAttributes();
    this.onPreferencesChanged?.(this.mode, this.intensity);
    this.onNotice?.({ kind: 'glass_intensity_changed', intensity: next });
    if (this.capabilities.nativeSupported) {
      this.scheduleDebouncedNativeSync();
    }
  }

  /** 外部主题明暗、自定义背景色或 followSystem 变更时显式通知原生玻璃同步；副窗收到远端广播仅做只读能力刷新。 */
  notifyThemeChanged(immediate = false, source: 'local' | 'remote' = 'local'): void {
    if (!this.capabilities.nativeSupported) return;
    if (!this.isPrimaryWindow && source === 'remote') {
      void this.refreshNativeCapabilities();
      return;
    }
    const nextSig = requestSignature(this.buildApplyRequest());
    if (nextSig !== this.lastSyncedSignature) {
      if (immediate) {
        this.clearPendingDebounce();
        void this.syncNativeWindowGlass();
      } else {
        this.scheduleDebouncedNativeSync();
      }
    }
  }

  private async refreshNativeCapabilities(): Promise<void> {
    const transport = this.transport;
    if (!transport?.getLiquidGlassCapabilities) return;
    const gen = this.syncGeneration;
    try {
      const caps = await transport.getLiquidGlassCapabilities();
      if (gen !== this.syncGeneration) return;
      this.capabilities = caps;
      this.lastSyncedSignature = requestSignature(this.buildApplyRequest());
      this.applyDocumentAttributes();
    } catch (err) {
      if (gen !== this.syncGeneration) return;
      const normalized = normalizeCommandError(err);
      this.nativeSyncError = normalized.message;
      this.logs.push('WARN', 'GLASS', `refreshNativeCapabilities failed: ${normalized.message}`);
    }
  }

  async syncNativeWindowGlass(force = false): Promise<void> {
    const transport = this.transport;
    if (!transport?.applyWindowLiquidGlass) return;
    const req = this.buildApplyRequest();
    const sig = requestSignature(req);
    if (!force && sig === this.lastSyncedSignature) {
      return;
    }
    const gen = this.syncGeneration;
    const seq = ++this.applySeq;
    try {
      const updated = await transport.applyWindowLiquidGlass(req);
      if (gen !== this.syncGeneration || seq !== this.applySeq) return;
      this.lastSyncedSignature = sig;
      this.nativeSyncError = null;
      this.capabilities = updated;
      this.applyDocumentAttributes();
    } catch (err) {
      if (gen !== this.syncGeneration || seq !== this.applySeq) return;
      const normalized = normalizeCommandError(err);
      this.nativeSyncError = normalized.message;
      this.capabilities = {
        ...this.capabilities,
        active: false,
      };
      this.applyDocumentAttributes();
      this.logs.push('WARN', 'GLASS', `applyWindowLiquidGlass failed: ${normalized.message}`);
    }
  }

  destroy(): void {
    this.syncGeneration += 1;
    this.applySeq += 1;
    this.clearPendingDebounce();
    this.lastSyncedSignature = null;
    this.isPrimaryWindow = true;
    this.transport = null;
    if (this.themeObserver) {
      this.themeObserver.disconnect();
      this.themeObserver = null;
    }
  }
}
