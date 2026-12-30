import { isTauriRuntime, normalizeCommandError, type StudioTransport } from '../transport';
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

export const GLASS_SURFACE_STORAGE_KEY = 'mm3a-studio:glass-surface';

export const GLASS_MODES: readonly GlassSurfaceMode[] = ['off', 'frosted', 'liquid'];
export const GLASS_INTENSITIES: readonly GlassIntensity[] = ['subtle', 'balanced', 'vivid'];

export const DEFAULT_GLASS_MODE: GlassSurfaceMode = 'liquid';
export const DEFAULT_GLASS_INTENSITY: GlassIntensity = 'balanced';
export const DEFAULT_POPOVER_CORNER_RADIUS_PX = 20;
const THEME_SYNC_DEBOUNCE_MS = 40;

export const DEFAULT_WEB_GLASS_CAPABILITIES: Readonly<LiquidGlassCapabilitiesDto> = {
  nativeSupported: false,
  active: false,
  backend: 'web-liquid-glass',
  platform: 'web',
};

export interface GlassThemeContext {
  colorScheme: ThemeBaseScheme;
  tintHex: string | null;
}

export function isGlassSurfaceMode(value: unknown): value is GlassSurfaceMode {
  return value === 'off' || value === 'frosted' || value === 'liquid';
}

export function isGlassIntensity(value: unknown): value is GlassIntensity {
  return value === 'subtle' || value === 'balanced' || value === 'vivid';
}

interface StoredGlassSurface {
  mode: GlassSurfaceMode;
  intensity: GlassIntensity;
}

function parseStoredGlassSurface(raw: string | null): StoredGlassSurface {
  if (!raw) {
    return { mode: DEFAULT_GLASS_MODE, intensity: DEFAULT_GLASS_INTENSITY };
  }
  const trimmed = raw.trim();
  if (isGlassSurfaceMode(trimmed)) {
    return { mode: trimmed, intensity: DEFAULT_GLASS_INTENSITY };
  }
  try {
    const parsed: unknown = JSON.parse(trimmed);
    if (typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed)) {
      const record = parsed as Record<string, unknown>;
      return {
        mode: isGlassSurfaceMode(record.mode) ? record.mode : DEFAULT_GLASS_MODE,
        intensity: isGlassIntensity(record.intensity) ? record.intensity : DEFAULT_GLASS_INTENSITY,
      };
    }
  } catch {
    // 非法存储内容安全回退至默认值，不阻断首帧渲染。
  }
  return { mode: DEFAULT_GLASS_MODE, intensity: DEFAULT_GLASS_INTENSITY };
}

function readGlassStorage(): string | null {
  if (typeof window === 'undefined') return null;
  try {
    return window.localStorage.getItem(GLASS_SURFACE_STORAGE_KEY);
  } catch {
    return null;
  }
}

function writeGlassStorage(state: StoredGlassSurface): boolean {
  if (typeof window === 'undefined') return true;
  try {
    window.localStorage.setItem(GLASS_SURFACE_STORAGE_KEY, JSON.stringify(state));
    return true;
  } catch {
    return false;
  }
}

function inferDocumentThemeContext(): GlassThemeContext {
  if (typeof document === 'undefined') {
    return { colorScheme: 'dark', tintHex: null };
  }
  const root = document.documentElement;
  const isLight =
    root.dataset.theme === 'sakura-sky' ||
    root.style.colorScheme === 'light' ||
    (root.dataset.theme !== undefined &&
      !root.classList.contains('dark') &&
      root.style.colorScheme !== 'dark');
  const rawBg = root.style.getPropertyValue('--color-studio-bg').trim();
  return {
    colorScheme: isLight ? 'light' : 'dark',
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
  ].join('|');
}

export class GlassStore {
  mode = $state<GlassSurfaceMode>(DEFAULT_GLASS_MODE);
  intensity = $state<GlassIntensity>(DEFAULT_GLASS_INTENSITY);
  capabilities = $state<LiquidGlassCapabilitiesDto>({ ...DEFAULT_WEB_GLASS_CAPABILITIES });
  nativeSyncError = $state<string | null>(null);

  private transport: StudioTransport | null = null;
  private syncGeneration = 0;
  private storageListenerAttached = false;
  private themeObserver: MutationObserver | null = null;
  private debounceTimer: ReturnType<typeof setTimeout> | null = null;
  private lastSyncedSignature: string | null = null;
  private readonly logs: LogsStore;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly getThemeContext?: () => GlassThemeContext;

  private readonly handleStorageEvent = (event: StorageEvent): void => {
    if (event.key !== GLASS_SURFACE_STORAGE_KEY) return;
    const next = parseStoredGlassSurface(event.newValue);
    this.mode = next.mode;
    this.intensity = next.intensity;
    this.applyDocumentAttributes();
    // 发起窗口已完成对双窗的后端同步；接收窗口仅刷新只读能力状态，避免双窗循环写 RPC。
    if (this.capabilities.nativeSupported) {
      void this.refreshNativeCapabilities();
    }
  };

  constructor(options: {
    logs: LogsStore;
    onNotice?: (notice: ActionNotice) => void;
    getThemeContext?: () => GlassThemeContext;
  }) {
    this.logs = options.logs;
    this.onNotice = options.onNotice;
    this.getThemeContext = options.getThemeContext;
  }

  private resolveThemeContext(): GlassThemeContext {
    if (this.getThemeContext) {
      const ctx = this.getThemeContext();
      return {
        colorScheme: ctx.colorScheme === 'light' ? 'light' : 'dark',
        tintHex: ctx.tintHex && isValidHexColor(ctx.tintHex) ? ctx.tintHex.toLowerCase() : null,
      };
    }
    return inferDocumentThemeContext();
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
      if (!this.capabilities.nativeSupported) return;
      const nextSig = requestSignature(this.buildApplyRequest());
      if (nextSig !== this.lastSyncedSignature) {
        this.scheduleDebouncedNativeSync();
      }
    });
    this.themeObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['data-theme', 'class', 'style'],
    });
  }

  applyDocumentAttributes(): void {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    root.dataset.glass = this.mode;
    root.dataset.glassIntensity = this.intensity;
    root.dataset.nativeGlass =
      this.capabilities.nativeSupported && this.capabilities.active && this.mode !== 'off'
        ? '1'
        : '0';
  }

  hydrateFromStorage(): void {
    const stored = parseStoredGlassSurface(readGlassStorage());
    this.mode = stored.mode;
    this.intensity = stored.intensity;
    this.applyDocumentAttributes();
  }

  attachStorageListener(): void {
    if (typeof window === 'undefined' || this.storageListenerAttached) return;
    window.addEventListener('storage', this.handleStorageEvent);
    this.storageListenerAttached = true;
    this.attachThemeObserver();
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.syncGeneration;
    this.clearPendingDebounce();
    this.lastSyncedSignature = null;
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
        await this.syncNativeWindowGlass(true);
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
    writeGlassStorage({ mode: this.mode, intensity: this.intensity });
    this.applyDocumentAttributes();
    this.onNotice?.({ kind: 'glass_mode_changed', mode: next });
    if (this.capabilities.nativeSupported) {
      this.clearPendingDebounce();
      void this.syncNativeWindowGlass();
    }
  }

  setIntensity(next: GlassIntensity): void {
    if (this.intensity === next) return;
    this.intensity = next;
    writeGlassStorage({ mode: this.mode, intensity: this.intensity });
    this.applyDocumentAttributes();
    this.onNotice?.({ kind: 'glass_intensity_changed', intensity: next });
    if (this.capabilities.nativeSupported) {
      this.scheduleDebouncedNativeSync();
    }
  }

  /** 外部主题明暗或自定义背景色变更时显式通知原生玻璃防抖重同步。 */
  notifyThemeChanged(): void {
    if (!this.capabilities.nativeSupported) return;
    const nextSig = requestSignature(this.buildApplyRequest());
    if (nextSig !== this.lastSyncedSignature) {
      this.scheduleDebouncedNativeSync();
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
    } catch {
      // 跨窗只读探测失败时保留现有状态，不干扰当前会话。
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
    try {
      const updated = await transport.applyWindowLiquidGlass(req);
      if (gen !== this.syncGeneration) return;
      this.lastSyncedSignature = sig;
      this.nativeSyncError = null;
      this.capabilities = updated;
      this.applyDocumentAttributes();
    } catch (err) {
      if (gen !== this.syncGeneration) return;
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
    this.clearPendingDebounce();
    this.lastSyncedSignature = null;
    this.transport = null;
    if (this.themeObserver) {
      this.themeObserver.disconnect();
      this.themeObserver = null;
    }
    if (typeof window !== 'undefined' && this.storageListenerAttached) {
      window.removeEventListener('storage', this.handleStorageEvent);
      this.storageListenerAttached = false;
    }
  }
}
