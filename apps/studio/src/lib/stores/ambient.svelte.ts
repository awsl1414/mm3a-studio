import type { BurstVariant } from '../ambient-effects-engine';
import {
  advanceSecretKeywordBuffer,
  isEditableEventTarget,
  resolveFestivalId,
  SECRET_ACOUSTIC_QUOTE_COUNT,
} from '../easter-eggs';
import type {
  AmbientEffectIntensity,
  AmbientVisualEffect,
  FestivalId,
  SecretKeywordId,
} from '../types';
import type { LogsStore } from './logs.svelte';
import type { ThemeStore } from './theme.svelte';

export type FallingDropKind =
  | 'gift'
  | 'red-packet'
  | 'lantern'
  | 'zongzi'
  | 'mooncake'
  | 'candy'
  | 'pumpkin'
  | 'heart'
  | 'bubble'
  | 'firework-tag';

export interface FallingDropItem {
  id: string;
  festivalId: FestivalId;
  kind: FallingDropKind;
  xPct: number;
  driftSeed: number;
  durationMs: number;
  quoteIndex: number;
}

export interface PendingAmbientBurst {
  seq: number;
  x?: number;
  y?: number;
  variant: BurstVariant;
  festival?: FestivalId | null;
}

export interface OpenedDropResult {
  dropId: string;
  festivalId: FestivalId;
  kind: FallingDropKind;
  quoteIndex: number;
  openedDropCount: number;
  triggerMascotHappy: true;
}

export interface AmbientStoreOptions {
  themeStore?: ThemeStore;
  logs?: LogsStore;
  nowProvider?: () => Date;
  rng?: () => number;
  onDropOpened?: (result: OpenedDropResult) => void;
  onSecretKeyword?: (keyword: SecretKeywordId) => void;
}

const FESTIVAL_DROP_KINDS: Readonly<Record<FestivalId, readonly FallingDropKind[]>> = {
  'new-year': ['firework-tag', 'gift'],
  'spring-festival': ['red-packet', 'lantern', 'firework-tag'],
  'lantern-festival': ['lantern', 'firework-tag'],
  valentines: ['heart', 'candy', 'gift'],
  'april-fools': ['bubble', 'candy'],
  'labor-day': ['bubble', 'firework-tag'],
  '520-day': ['heart', 'gift'],
  'childrens-day': ['candy', 'bubble', 'gift'],
  'dragon-boat': ['zongzi'],
  qixi: ['heart', 'lantern'],
  'mid-autumn': ['mooncake', 'lantern'],
  'national-day': ['firework-tag', 'lantern'],
  '1024-day': ['bubble', 'firework-tag'],
  halloween: ['pumpkin', 'candy'],
  christmas: ['gift', 'candy'],
};

const DEFAULT_DROP_SHOWER_COUNT = 5;
const MAX_ACTIVE_FALLING_DROPS = 12;
const DROP_DURATION_MIN_MS = 6_600;
const DROP_DURATION_MAX_MS = 9_600;
const DROP_EXPIRY_GRACE_MS = 450;

/** 返回指定节日对应的可点击飘落物造型池。 */
export function dropKindsForFestival(festivalId: FestivalId): readonly FallingDropKind[] {
  return FESTIVAL_DROP_KINDS[festivalId];
}

/**
 * 全局氛围视觉特效、15 节日通用掉落彩蛋互动与一次性星尘烟花响应式 Store：
 * - 持久化字段（`effect`、`intensity`、`festiveEasterEggsEnabled`）与 `ThemeStore` 单一归口同步，
 *   经 `studio://preferences-updated` 跨窗口实时一致；
 * - 严格默认关闭（`effect = 'off'`），纯净监听模式或系统减弱动态下自动静音停机。
 */
export class AmbientStore {
  private localEffect = $state<AmbientVisualEffect>('off');
  private localIntensity = $state<AmbientEffectIntensity>('balanced');
  private localFestiveEasterEggsEnabled = $state<boolean>(true);
  private clockNow = $state<Date>(new Date());

  previewFestivalOverride = $state<FestivalId | null>(null);
  fallingDrops = $state<FallingDropItem[]>([]);
  openedDropCount = $state<number>(0);
  lastOpenedDrop = $state<OpenedDropResult | null>(null);
  pendingBurst = $state<PendingAmbientBurst | null>(null);
  lastSecretKeyword = $state<SecretKeywordId | null>(null);

  private readonly themeStore?: ThemeStore;
  private readonly logs?: LogsStore;
  private readonly nowProvider: () => Date;
  private readonly rng: () => number;
  private readonly onDropOpened?: (result: OpenedDropResult) => void;
  private readonly onSecretKeywordCallback?: (keyword: SecretKeywordId) => void;

  private dropIdSeq = 0;
  private quoteCursor = 0;
  private burstSeq = 0;
  private secretKeywordBuffer = '';
  private dropExpiryTimers = new Map<string, ReturnType<typeof setTimeout>>();

  detectedFestival = $derived<FestivalId | null>(resolveFestivalId(this.clockNow));
  activeFestival = $derived<FestivalId | null>(
    this.previewFestivalOverride ?? (this.festiveEasterEggsEnabled ? this.detectedFestival : null),
  );

  constructor(options: AmbientStoreOptions = {}) {
    this.themeStore = options.themeStore;
    this.logs = options.logs;
    this.nowProvider = options.nowProvider ?? (() => new Date());
    this.rng = options.rng ?? Math.random;
    this.onDropOpened = options.onDropOpened;
    this.onSecretKeywordCallback = options.onSecretKeyword;
    this.clockNow = this.nowProvider();
  }

  get effect(): AmbientVisualEffect {
    return this.themeStore ? this.themeStore.ambientEffect : this.localEffect;
  }

  get intensity(): AmbientEffectIntensity {
    return this.themeStore ? this.themeStore.ambientEffectIntensity : this.localIntensity;
  }

  get festiveEasterEggsEnabled(): boolean {
    return this.themeStore
      ? this.themeStore.festiveEasterEggsEnabled
      : this.localFestiveEasterEggsEnabled;
  }

  setEffect(effect: AmbientVisualEffect): void {
    if (this.themeStore) {
      this.themeStore.setAmbientEffect(effect);
    } else {
      this.localEffect = effect;
    }
    this.logs?.push('INFO', 'AMBIENT', `Ambient effect -> ${effect}`);
  }

  setIntensity(intensity: AmbientEffectIntensity): void {
    if (this.themeStore) {
      this.themeStore.setAmbientEffectIntensity(intensity);
    } else {
      this.localIntensity = intensity;
    }
  }

  setFestiveEasterEggsEnabled(enabled: boolean): void {
    if (this.themeStore) {
      this.themeStore.setFestiveEasterEggsEnabled(enabled);
    } else {
      this.localFestiveEasterEggsEnabled = enabled;
    }
    if (!enabled && this.previewFestivalOverride === null) {
      this.clearFallingDrops();
    }
  }

  /** 在设置页一键切换预览任意 15 个节日，不篡改持久化设置。 */
  setPreviewFestivalOverride(festival: FestivalId | null): void {
    this.previewFestivalOverride = festival;
  }

  refreshClock(now?: Date): void {
    this.clockNow = now ?? this.nowProvider();
  }

  /**
   * 触发一场指定节日（或当前活跃节日，默认圣诞）的可点击掉落彩蛋雨（默认 5 个），
   * 水平分层分布防扎堆并自带落地到期回收。
   */
  triggerFestivalDropShower(
    festivalId?: FestivalId,
    count: number = DEFAULT_DROP_SHOWER_COUNT,
  ): FallingDropItem[] {
    const targetFestival: FestivalId = festivalId ?? this.activeFestival ?? 'christmas';
    const kindPool = FESTIVAL_DROP_KINDS[targetFestival];
    const safeCount = Math.max(1, Math.min(MAX_ACTIVE_FALLING_DROPS, Math.round(count)));
    const created: FallingDropItem[] = [];
    const spanStart = 12;
    const spanWidth = 76;
    const kindStartOffset = this.dropIdSeq;

    for (let i = 0; i < safeCount; i++) {
      const slotWidth = spanWidth / safeCount;
      const jitter = (this.rng() - 0.5) * slotWidth * 0.65;
      const rawX = spanStart + slotWidth * (i + 0.5) + jitter;
      const xPct = Math.round(Math.max(8, Math.min(92, rawX)) * 10) / 10;
      const kind = kindPool[(kindStartOffset + i) % kindPool.length];
      const durationMs = Math.round(
        DROP_DURATION_MIN_MS + this.rng() * (DROP_DURATION_MAX_MS - DROP_DURATION_MIN_MS),
      );
      const quoteIndex = this.quoteCursor % SECRET_ACOUSTIC_QUOTE_COUNT;
      this.quoteCursor += 1;

      const id = `drop-${++this.dropIdSeq}`;
      const item: FallingDropItem = {
        id,
        festivalId: targetFestival,
        kind,
        xPct,
        driftSeed: Math.round(this.rng() * 10_000) / 1_000,
        durationMs,
        quoteIndex,
      };
      created.push(item);

      const timer = setTimeout(() => {
        this.dismissFallingDrop(id);
      }, durationMs + DROP_EXPIRY_GRACE_MS);
      this.dropExpiryTimers.set(id, timer);
    }

    const combined = [...this.fallingDrops, ...created];
    while (combined.length > MAX_ACTIVE_FALLING_DROPS) {
      const evicted = combined.shift();
      if (evicted) {
        this.clearDropTimer(evicted.id);
      }
    }
    this.fallingDrops = combined;
    this.logs?.push(
      'INFO',
      'EASTER_EGG',
      `Festival drop shower spawned (${targetFestival} x${created.length})`,
    );
    return created;
  }

  /** 语义便捷入口：一键触发圣诞礼物盒飘落。 */
  triggerChristmasGiftShower(count: number = DEFAULT_DROP_SHOWER_COUNT): FallingDropItem[] {
    return this.triggerFestivalDropShower('christmas', count);
  }

  /**
   * 拆开任意节日飘落彩蛋：移出队列、更新开启计数、在点击坐标触发该节日专属配色星尘爆破，
   * 并回调该节日专属惊喜文案与助教开心反馈。
   */
  openFallingDrop(dropId: string, screenX?: number, screenY?: number): OpenedDropResult | null {
    const idx = this.fallingDrops.findIndex((item) => item.id === dropId);
    if (idx < 0) {
      return null;
    }
    const target = this.fallingDrops[idx];
    this.clearDropTimer(dropId);
    this.fallingDrops = this.fallingDrops.filter((item) => item.id !== dropId);
    this.openedDropCount += 1;

    const variant: BurstVariant = target.festivalId === 'christmas' ? 'gift' : 'festival';
    this.triggerCelebrationBurst(screenX, screenY, variant, target.festivalId);

    const result: OpenedDropResult = {
      dropId,
      festivalId: target.festivalId,
      kind: target.kind,
      quoteIndex: target.quoteIndex,
      openedDropCount: this.openedDropCount,
      triggerMascotHappy: true,
    };
    this.lastOpenedDrop = result;
    this.onDropOpened?.(result);
    this.logs?.push(
      'INFO',
      'EASTER_EGG',
      `Opened drop ${dropId} (${target.festivalId}/${target.kind}) -> quote #${target.quoteIndex + 1}`,
    );
    return result;
  }

  dismissFallingDrop(dropId: string): void {
    this.clearDropTimer(dropId);
    if (this.fallingDrops.some((item) => item.id === dropId)) {
      this.fallingDrops = this.fallingDrops.filter((item) => item.id !== dropId);
    }
  }

  clearFallingDrops(): void {
    for (const timer of this.dropExpiryTimers.values()) {
      clearTimeout(timer);
    }
    this.dropExpiryTimers.clear();
    this.fallingDrops = [];
  }

  /** 触发一次性全屏星尘礼花爆破（支持按节日定制星尘色板）。 */
  triggerCelebrationBurst(
    x?: number,
    y?: number,
    variant: BurstVariant = 'celebration',
    festival: FestivalId | null = null,
  ): PendingAmbientBurst {
    const next: PendingAmbientBurst = {
      seq: ++this.burstSeq,
      x,
      y,
      variant,
      festival,
    };
    this.pendingBurst = next;
    return next;
  }

  consumePendingBurst(seq?: number): PendingAmbientBurst | null {
    const current = this.pendingBurst;
    if (!current) return null;
    if (seq !== undefined && current.seq !== seq) {
      return null;
    }
    this.pendingBurst = null;
    return current;
  }

  /** 纯净监听模式或系统减弱动态开启时，强制静音停机氛围层与节日掉落互动。 */
  isEffectivelySuppressed(pureMonitorMode: boolean, reducedMotion: boolean): boolean {
    return pureMonitorMode || reducedMotion;
  }

  /** 判定全屏 Canvas 覆盖层是否应当挂载（默认关闭态严格为 `false`，达成 0 Canvas / 0 RAF）。 */
  isCanvasActive(pureMonitorMode: boolean, reducedMotion: boolean): boolean {
    if (this.isEffectivelySuppressed(pureMonitorMode, reducedMotion)) {
      return false;
    }
    return this.effect !== 'off' || this.pendingBurst !== null;
  }

  handleSecretKeyword(keyword: SecretKeywordId): void {
    this.lastSecretKeyword = keyword;
    switch (keyword) {
      case 'snow':
        this.setEffect('snowfall');
        this.triggerCelebrationBurst(undefined, undefined, 'celebration');
        break;
      case 'sakura':
        this.setEffect('sakura-petals');
        this.triggerCelebrationBurst(undefined, undefined, 'celebration');
        break;
      case 'xmas':
        this.setPreviewFestivalOverride('christmas');
        this.setEffect('festive-seasonal');
        this.triggerChristmasGiftShower();
        this.triggerCelebrationBurst(undefined, undefined, 'gift', 'christmas');
        break;
      case 'gift': {
        const target = this.activeFestival ?? 'christmas';
        this.triggerFestivalDropShower(target);
        this.triggerCelebrationBurst(
          undefined,
          undefined,
          target === 'christmas' ? 'gift' : 'festival',
          target,
        );
        break;
      }
    }
    this.onSecretKeywordCallback?.(keyword);
    this.logs?.push('INFO', 'EASTER_EGG', `Secret keyword activated: ${keyword}`);
  }

  handleGlobalKeydown = (event: KeyboardEvent): SecretKeywordId | null => {
    if (isEditableEventTarget(event.target)) {
      return null;
    }
    const { nextBuffer, matched } = advanceSecretKeywordBuffer(this.secretKeywordBuffer, event.key);
    this.secretKeywordBuffer = nextBuffer;
    if (matched) {
      this.handleSecretKeyword(matched);
    }
    return matched;
  };

  destroy(): void {
    this.clearFallingDrops();
    this.pendingBurst = null;
    this.secretKeywordBuffer = '';
  }

  private clearDropTimer(dropId: string): void {
    const timer = this.dropExpiryTimers.get(dropId);
    if (timer !== undefined) {
      clearTimeout(timer);
      this.dropExpiryTimers.delete(dropId);
    }
  }
}
