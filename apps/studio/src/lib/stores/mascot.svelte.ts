import { MASCOT_LIMITS, MASCOT_PERSONA_IDS, MASCOT_SIZES } from '../constants';
import { isValidAvatarDataUrl } from '../mascot-avatar';
import type { StudioTransport } from '../transport';
import type {
  AvatarErrorCode,
  MascotConfig,
  MascotDesktopStateDto,
  MascotDockEdge,
  MascotFloatingPosition,
  MascotPersonaId,
  MascotSize,
  MascotSpawnAnchorDto,
} from '../types';
import type { ThemeStore } from './theme.svelte';

export const MASCOT_CONFIG_STORAGE_KEY = 'mm3a-studio:mascot-config';
export const LEGACY_ASSISTANT_AVATAR_STORAGE_KEY = 'mm3a-studio:assistant-avatar';

function readStorage(key: string): string | null {
  if (typeof window === 'undefined') return null;
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string | null): { ok: boolean; quotaExceeded: boolean } {
  if (typeof window === 'undefined') return { ok: true, quotaExceeded: false };
  try {
    if (value === null) {
      window.localStorage.removeItem(key);
    } else {
      window.localStorage.setItem(key, value);
    }
    return { ok: true, quotaExceeded: false };
  } catch (err) {
    const isQuota =
      err instanceof DOMException &&
      (err.name === 'QuotaExceededError' || err.name === 'NS_ERROR_DOM_QUOTA_REACHED');
    return { ok: false, quotaExceeded: isQuota };
  }
}

function sliceCodePoints(input: string, maxLen: number): string {
  const chars = Array.from(input);
  return chars.length <= maxLen ? input : chars.slice(0, maxLen).join('');
}

export function isMascotPersonaId(raw: unknown): raw is MascotPersonaId {
  return typeof raw === 'string' && (MASCOT_PERSONA_IDS as readonly string[]).includes(raw);
}

export function isMascotSize(raw: unknown): raw is MascotSize {
  return typeof raw === 'string' && (MASCOT_SIZES as readonly string[]).includes(raw);
}

export function sanitizeMascotName(raw: unknown): string {
  if (typeof raw !== 'string') return '';
  const singleLine = raw.replace(/[\r\n]+/g, ' ').trim();
  return sliceCodePoints(singleLine, MASCOT_LIMITS.NAME_MAX_LEN);
}

export function sanitizeMascotGreeting(raw: unknown): string {
  if (typeof raw !== 'string') return '';
  const singleLine = raw.replace(/[\r\n]+/g, ' ').trim();
  return sliceCodePoints(singleLine, MASCOT_LIMITS.CUSTOM_GREETING_MAX_LEN);
}

export function clampFloatingOpacity(raw: unknown): number {
  if (typeof raw !== 'number' || !Number.isFinite(raw)) {
    return MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY;
  }
  const clamped = Math.max(
    MASCOT_LIMITS.FLOATING_OPACITY_MIN,
    Math.min(MASCOT_LIMITS.FLOATING_OPACITY_MAX, raw),
  );
  return Math.round(clamped * 100) / 100;
}

export function sanitizeFloatingPosition(raw: unknown): MascotFloatingPosition | null {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
    return null;
  }
  const rec = raw as Record<string, unknown>;
  if (
    typeof rec.x !== 'number' ||
    typeof rec.y !== 'number' ||
    !Number.isFinite(rec.x) ||
    !Number.isFinite(rec.y)
  ) {
    return null;
  }
  return {
    x: Math.round(rec.x),
    y: Math.round(rec.y),
  };
}

export function createDefaultMascotConfig(): MascotConfig {
  return {
    name: '',
    persona: 'mia',
    size: 'balanced',
    audioReactive: true,
    interactiveBubble: true,
    floatingCompanion: false,
    floatingOpacity: MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY,
    customGreeting: '',
    floatingPosition: null,
    desktopRoaming: true,
    desktopDockPopover: true,
  };
}

export function createDefaultDesktopMascotState(): MascotDesktopStateDto {
  return {
    supported: true,
    active: false,
    ready: false,
    dockedToPopover: false,
    dockEdge: null,
    dockPopoverEnabled: true,
    isWayland: false,
    logicalX: null,
    logicalY: null,
  };
}

export interface MascotStoreOptions {
  themeStore?: ThemeStore;
}

export class MascotStore {
  name = $state<string>('');
  persona = $state<MascotPersonaId>('mia');
  size = $state<MascotSize>('balanced');
  audioReactive = $state<boolean>(true);
  interactiveBubble = $state<boolean>(true);
  floatingCompanion = $state<boolean>(false);
  floatingOpacity = $state<number>(MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY);
  customGreeting = $state<string>('');
  floatingPosition = $state<MascotFloatingPosition | null>(null);
  desktopRoaming = $state<boolean>(true);
  desktopDockPopover = $state<boolean>(true);

  /** 独立透明桌面桌宠窗口实时运行态（跨 main / mascot 窗口经由宿主事件同步）。 */
  desktopState = $state<MascotDesktopStateDto>(createDefaultDesktopMascotState());

  /** 瞬态互动状态（不落盘）。 */
  tapActive = $state<boolean>(false);
  tapCount = $state<number>(0);
  bubbleQuoteIndex = $state<number>(0);
  customizerOpen = $state<boolean>(false);

  /** 独立实例化（无 ThemeStore 注入，如单测）时的本地头像与错误码状态。 */
  private standaloneAvatar = $state<string | null>(null);
  private standaloneAvatarError = $state<AvatarErrorCode | null>(null);
  private readonly themeStore: ThemeStore | null;
  private transport: StudioTransport | null = null;
  private unlistenState: (() => void) | null = null;
  private storageListener: ((event: StorageEvent) => void) | null = null;
  private tapTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(options: MascotStoreOptions = {}) {
    this.themeStore = options.themeStore ?? null;
  }

  get customAvatar(): string | null {
    return this.themeStore ? this.themeStore.customAssistantAvatar : this.standaloneAvatar;
  }

  get avatarErrorCode(): AvatarErrorCode | null {
    return this.themeStore ? this.themeStore.avatarErrorCode : this.standaloneAvatarError;
  }

  get pureMonitorMode(): boolean {
    return this.themeStore ? this.themeStore.pureMonitorMode : false;
  }

  get desktopActive(): boolean {
    return this.desktopState.active && !this.pureMonitorMode;
  }

  get desktopDockedPopover(): boolean {
    return this.desktopState.dockedToPopover;
  }

  get desktopDockEdge(): MascotDockEdge | null {
    return this.desktopState.dockEdge;
  }

  toConfig(): MascotConfig {
    return {
      name: this.name,
      persona: this.persona,
      size: this.size,
      audioReactive: this.audioReactive,
      interactiveBubble: this.interactiveBubble,
      floatingCompanion: this.floatingCompanion,
      floatingOpacity: this.floatingOpacity,
      customGreeting: this.customGreeting,
      floatingPosition: this.floatingPosition ? { ...this.floatingPosition } : null,
      desktopRoaming: this.desktopRoaming,
      desktopDockPopover: this.desktopDockPopover,
    };
  }

  private persistConfig(): void {
    writeStorage(MASCOT_CONFIG_STORAGE_KEY, JSON.stringify(this.toConfig()));
  }

  hydrateFromStorage(): void {
    const defaults = createDefaultMascotConfig();
    const raw = readStorage(MASCOT_CONFIG_STORAGE_KEY);
    if (raw) {
      try {
        const parsed: unknown = JSON.parse(raw);
        if (typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed)) {
          const obj = parsed as Record<string, unknown>;
          this.name = sanitizeMascotName(obj.name);
          this.persona = isMascotPersonaId(obj.persona) ? obj.persona : defaults.persona;
          this.size = isMascotSize(obj.size) ? obj.size : defaults.size;
          this.audioReactive =
            typeof obj.audioReactive === 'boolean' ? obj.audioReactive : defaults.audioReactive;
          this.interactiveBubble =
            typeof obj.interactiveBubble === 'boolean'
              ? obj.interactiveBubble
              : defaults.interactiveBubble;
          this.floatingCompanion =
            typeof obj.floatingCompanion === 'boolean'
              ? obj.floatingCompanion
              : defaults.floatingCompanion;
          this.floatingOpacity = clampFloatingOpacity(obj.floatingOpacity);
          this.customGreeting = sanitizeMascotGreeting(obj.customGreeting);
          this.floatingPosition = sanitizeFloatingPosition(obj.floatingPosition);
          this.desktopRoaming = typeof obj.desktopRoaming === 'boolean' ? obj.desktopRoaming : true;
          this.desktopDockPopover =
            typeof obj.desktopDockPopover === 'boolean' ? obj.desktopDockPopover : true;
        }
      } catch {
        this.applyConfigObject(defaults);
      }
    } else {
      this.applyConfigObject(defaults);
    }

    // 无缝兼容读取旧 `mm3a-studio:assistant-avatar` 键（严守合法 data:image/ 校验）。
    const legacyAvatar = readStorage(LEGACY_ASSISTANT_AVATAR_STORAGE_KEY);
    const validLegacy = legacyAvatar && isValidAvatarDataUrl(legacyAvatar) ? legacyAvatar : null;
    if (this.themeStore) {
      if (this.themeStore.customAssistantAvatar === null && validLegacy !== null) {
        this.themeStore.customAssistantAvatar = validLegacy;
      }
    } else {
      this.standaloneAvatar = validLegacy;
    }
  }

  /** 监听跨窗口 `localStorage` 变更，确保主窗工坊调整角色/爱称/不透明度时桌面桌宠即时同步。 */
  attachStorageListener(): void {
    if (typeof window === 'undefined' || this.storageListener) return;
    this.storageListener = (event: StorageEvent) => {
      if (
        event.key === MASCOT_CONFIG_STORAGE_KEY ||
        event.key === LEGACY_ASSISTANT_AVATAR_STORAGE_KEY
      ) {
        this.hydrateFromStorage();
      }
    };
    window.addEventListener('storage', this.storageListener);
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    if (this.unlistenState) {
      this.unlistenState();
      this.unlistenState = null;
    }
    this.transport = transport;
    if (transport.subscribeMascotState) {
      this.unlistenState = await transport.subscribeMascotState((next) => {
        this.syncDesktopStateFromHost(next);
      });
    }
    if (transport.getDesktopMascotState) {
      try {
        const current = await transport.getDesktopMascotState();
        this.syncDesktopStateFromHost(current);
      } catch {
        // 移动端或不支持桌宠的宿主环境保持默认未激活态。
      }
    }
  }

  syncDesktopStateFromHost(next: MascotDesktopStateDto): void {
    this.desktopState = { ...next };
  }

  async summonToDesktop(anchor?: MascotSpawnAnchorDto | null): Promise<MascotDesktopStateDto> {
    if (this.pureMonitorMode) {
      return this.desktopState;
    }
    if (this.transport?.summonDesktopMascot) {
      const next = await this.transport.summonDesktopMascot(anchor ?? null);
      this.syncDesktopStateFromHost(next);
      return next;
    }
    const fallback: MascotDesktopStateDto = {
      ...this.desktopState,
      active: true,
      ready: true,
    };
    this.syncDesktopStateFromHost(fallback);
    return fallback;
  }

  async recallFromDesktop(): Promise<MascotDesktopStateDto> {
    if (this.transport?.recallDesktopMascot) {
      const next = await this.transport.recallDesktopMascot();
      this.syncDesktopStateFromHost(next);
      return next;
    }
    const fallback: MascotDesktopStateDto = {
      ...this.desktopState,
      active: false,
      dockedToPopover: false,
      dockEdge: null,
    };
    this.syncDesktopStateFromHost(fallback);
    return fallback;
  }

  async setDesktopDockPopover(enabled: boolean): Promise<void> {
    this.desktopDockPopover = Boolean(enabled);
    this.persistConfig();
    if (this.transport?.setMascotDockPreference) {
      try {
        const next = await this.transport.setMascotDockPreference(this.desktopDockPopover);
        this.syncDesktopStateFromHost(next);
      } catch {
        // 保持本地偏好并在下次同步时对齐。
      }
    }
  }

  setDesktopRoaming(enabled: boolean): void {
    this.desktopRoaming = Boolean(enabled);
    this.persistConfig();
  }

  toggleDesktopRoaming(): void {
    this.setDesktopRoaming(!this.desktopRoaming);
  }

  private applyConfigObject(cfg: MascotConfig): void {
    this.name = cfg.name;
    this.persona = cfg.persona;
    this.size = cfg.size;
    this.audioReactive = cfg.audioReactive;
    this.interactiveBubble = cfg.interactiveBubble;
    this.floatingCompanion = cfg.floatingCompanion;
    this.floatingOpacity = cfg.floatingOpacity;
    this.customGreeting = cfg.customGreeting;
    this.floatingPosition = cfg.floatingPosition;
    this.desktopRoaming = cfg.desktopRoaming ?? true;
    this.desktopDockPopover = cfg.desktopDockPopover ?? true;
  }

  setName(raw: string): void {
    this.name = sanitizeMascotName(raw);
    this.persistConfig();
  }

  setPersona(persona: MascotPersonaId): void {
    if (!isMascotPersonaId(persona)) return;
    this.persona = persona;
    this.persistConfig();
  }

  setSize(size: MascotSize): void {
    if (!isMascotSize(size)) return;
    this.size = size;
    this.persistConfig();
  }

  setAudioReactive(enabled: boolean): void {
    this.audioReactive = Boolean(enabled);
    this.persistConfig();
  }

  setInteractiveBubble(enabled: boolean): void {
    this.interactiveBubble = Boolean(enabled);
    this.persistConfig();
  }

  setFloatingCompanion(enabled: boolean): void {
    this.floatingCompanion = Boolean(enabled);
    this.persistConfig();
  }

  setFloatingOpacity(opacity: number): void {
    this.floatingOpacity = clampFloatingOpacity(opacity);
    this.persistConfig();
  }

  setCustomGreeting(raw: string): void {
    this.customGreeting = sanitizeMascotGreeting(raw);
    this.persistConfig();
  }

  setFloatingPosition(pos: MascotFloatingPosition | null): void {
    this.floatingPosition = pos ? sanitizeFloatingPosition(pos) : null;
    this.persistConfig();
  }

  setPureMonitorMode(enabled: boolean): void {
    this.themeStore?.setPureMonitorMode(enabled);
    if (enabled && this.desktopState.active) {
      this.desktopState = {
        ...this.desktopState,
        active: false,
        dockedToPopover: false,
        dockEdge: null,
      };
    }
  }

  togglePureMonitorMode(): void {
    this.themeStore?.togglePureMonitorMode();
  }

  setCustomAvatar(dataUrl: string | null): boolean {
    if (this.themeStore) {
      return this.themeStore.setCustomAssistantAvatar(dataUrl);
    }
    this.standaloneAvatarError = null;
    if (dataUrl !== null && !isValidAvatarDataUrl(dataUrl)) {
      this.standaloneAvatarError = 'invalid_data_url';
      return false;
    }
    const res = writeStorage(LEGACY_ASSISTANT_AVATAR_STORAGE_KEY, dataUrl);
    if (!res.ok) {
      this.standaloneAvatarError = res.quotaExceeded
        ? 'storage_quota_exceeded'
        : 'storage_write_failed';
      return false;
    }
    this.standaloneAvatar = dataUrl;
    return true;
  }

  setAvatarErrorCode(code: AvatarErrorCode | null): void {
    if (this.themeStore) {
      this.themeStore.setAvatarErrorCode(code);
    } else {
      this.standaloneAvatarError = code;
    }
  }

  resetDefaults(options?: { includeAvatar?: boolean }): void {
    this.applyConfigObject(createDefaultMascotConfig());
    this.persistConfig();
    if (options?.includeAvatar) {
      this.setCustomAvatar(null);
    }
  }

  triggerTapReaction(): void {
    this.tapCount += 1;
    this.tapActive = true;
    if (this.tapTimer) {
      clearTimeout(this.tapTimer);
    }
    this.tapTimer = setTimeout(() => {
      this.tapActive = false;
      this.tapTimer = null;
    }, MASCOT_LIMITS.TAP_REACTION_MS);
  }

  cycleBubbleQuote(totalQuotes: number): void {
    const safeTotal = Math.max(1, totalQuotes);
    this.bubbleQuoteIndex = (this.bubbleQuoteIndex + 1) % safeTotal;
  }

  openCustomizer(): void {
    this.customizerOpen = true;
  }

  closeCustomizer(): void {
    this.customizerOpen = false;
  }

  setCustomizerOpen(open: boolean): void {
    this.customizerOpen = open;
  }

  destroy(): void {
    if (this.tapTimer) {
      clearTimeout(this.tapTimer);
      this.tapTimer = null;
    }
    if (this.unlistenState) {
      this.unlistenState();
      this.unlistenState = null;
    }
    if (typeof window !== 'undefined' && this.storageListener) {
      window.removeEventListener('storage', this.storageListener);
      this.storageListener = null;
    }
    this.transport = null;
    this.tapActive = false;
  }
}
