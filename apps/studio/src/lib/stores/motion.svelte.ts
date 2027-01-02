import {
  BUILTIN_MOTION_STYLE_IDS,
  type BuiltinMotionStyleId,
  DEFAULT_MOTION_STYLE_ID,
  type KineticMotionSpec,
  type MotionRegistry,
  type MotionStyleId,
  motionRegistry,
} from '../visual/motion-registry';

export const MOTION_STYLE_STORAGE_KEY = 'mm3a.studio.motion-style.v1';

export type { BuiltinMotionStyleId, KineticMotionSpec, MotionStyleId };
export { BUILTIN_MOTION_STYLE_IDS, DEFAULT_MOTION_STYLE_ID };

function readPersistedMotionStyle(registry: MotionRegistry): MotionStyleId {
  if (typeof window === 'undefined') return DEFAULT_MOTION_STYLE_ID;
  try {
    // arch-guard-ignore: no-business-localstorage (纯前端交互动效风格偏好暂未纳入宿主配置结构，独立持久化并安全降级)
    const raw = window.localStorage.getItem(MOTION_STYLE_STORAGE_KEY);
    if (raw && registry.has(raw)) {
      return raw;
    }
  } catch {
    // 受限沙箱或隐私模式下静默退回默认弹性包裹风格。
  }
  return DEFAULT_MOTION_STYLE_ID;
}

function writePersistedMotionStyle(id: MotionStyleId): void {
  if (typeof window === 'undefined') return;
  try {
    // arch-guard-ignore: no-business-localstorage (纯前端交互动效风格偏好暂未纳入宿主配置结构，独立持久化并安全降级)
    window.localStorage.setItem(MOTION_STYLE_STORAGE_KEY, id);
  } catch {
    // 受限环境忽略本地写入异常，保留内存态实时生效。
  }
}

export class MotionStore {
  private readonly registry: MotionRegistry;
  private storageListenerBound = false;

  styleId = $state<MotionStyleId>(DEFAULT_MOTION_STYLE_ID);
  /** 仅用于 DevLab / 单元测试显式手动覆盖；默认恒为 false，绝不因 OS/WebView reduced-motion 静默降级用户效果。 */
  reducedMotion = $state<boolean>(false);

  effectiveStyleId = $derived<MotionStyleId>(this.reducedMotion ? 'minimal' : this.styleId);
  effectiveSpec = $derived.by<KineticMotionSpec>(() =>
    this.registry.resolve(this.effectiveStyleId),
  );

  private readonly handleStorageEvent = (event: StorageEvent): void => {
    if (event.key !== null && event.key !== MOTION_STYLE_STORAGE_KEY) return;
    const raw = event.newValue;
    const next = raw && this.registry.has(raw) ? raw : DEFAULT_MOTION_STYLE_ID;
    if (next !== this.styleId) {
      this.styleId = next;
      this.applyDocumentAttribute();
    }
  };

  constructor(registry: MotionRegistry = motionRegistry) {
    this.registry = registry;
    this.styleId = readPersistedMotionStyle(registry);
    this.reducedMotion = false;
    this.applyDocumentAttribute();
    if (typeof window !== 'undefined') {
      window.addEventListener('storage', this.handleStorageEvent);
      this.storageListenerBound = true;
    }
  }

  applyDocumentAttribute(): void {
    if (typeof document === 'undefined') return;
    document.documentElement.dataset.motionStyle = this.effectiveStyleId;
  }

  setStyle(next: MotionStyleId): void {
    if (!this.registry.has(next)) return;
    this.styleId = next;
    writePersistedMotionStyle(next);
    this.applyDocumentAttribute();
  }

  hydrateFromStorage(): void {
    this.styleId = readPersistedMotionStyle(this.registry);
    this.applyDocumentAttribute();
  }

  setReducedMotionOverride(reduced: boolean): void {
    this.reducedMotion = reduced;
    this.applyDocumentAttribute();
  }

  destroy(): void {
    if (this.storageListenerBound && typeof window !== 'undefined') {
      window.removeEventListener('storage', this.handleStorageEvent);
      this.storageListenerBound = false;
    }
  }
}

export const motionStore = new MotionStore();
