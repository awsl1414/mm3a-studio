import type { BurstVariant } from '../ambient-effects-engine';
import {
  advanceExtendedSecretKeywordBuffer,
  type ExtendedSecretKeywordId,
  isCoreSecretKeyword,
  isEditableEventTarget,
  resolveFestivalId,
  SECRET_ACOUSTIC_QUOTE_COUNT,
  SECRET_KEYWORD_METADATA,
} from '../easter-eggs';
import {
  easterEggShowRegistry,
  type InteractiveShowId,
  type LegacyDropKind,
  type PropArtworkId,
  type PropTrajectory,
  type ShowAct,
  type ShowCategory,
  type ShowId,
} from '../easter-eggs/index';
import type { StudioTransport } from '../transport';
import type {
  AmbientEffectIntensity,
  AmbientVisualEffect,
  FestivalId,
  SecretKeywordId,
  StorageKvNamespace,
} from '../types';
import type { LogsStore } from './logs.svelte';
import type { ThemeStore } from './theme.svelte';

export type FallingDropKind = LegacyDropKind;

export interface FallingDropItem {
  id: string;
  festivalId: FestivalId;
  kind: FallingDropKind;
  artworkId: PropArtworkId;
  trajectory: PropTrajectory;
  sizePx: number;
  xPct: number;
  startYPct: number;
  driftSeed: number;
  durationMs: number;
  quoteIndex: number;
  wobbleSnap?: boolean;
}

export interface PendingAmbientBurst {
  seq: number;
  x?: number;
  y?: number;
  variant: BurstVariant;
  festival?: FestivalId | null;
}

export interface ActiveShowState {
  seq: number;
  showId: ShowId;
  festivalId: FestivalId | null;
  category: ShowCategory;
  act: ShowAct;
  durationMs: number;
  accentHex: string;
  triggerSource: 'manual' | 'keyword' | 'invite' | 'auto-daily' | 'interactive';
}

export interface PendingFestivalInvite {
  festivalId: FestivalId;
  dayKey: string;
  accentHex: string;
}

export interface PendingTheaterCommand {
  seq: number;
  kind: 'start' | 'stop' | 'prop-burst';
  showId?: ShowId;
  x?: number;
  y?: number;
}

export interface CommemorativeCardState {
  seq: number;
  source: 'prop' | 'badge' | 'keyword' | 'overdrive';
  showId: ShowId | null;
  festivalId: FestivalId | null;
  artworkId: PropArtworkId | null;
  quoteIndex: number | null;
  keyword: ExtendedSecretKeywordId | null;
  openedDropCount: number;
  accentHex: string;
}

export interface OpenedDropResult {
  dropId: string;
  festivalId: FestivalId;
  kind: FallingDropKind;
  artworkId: PropArtworkId;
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
  onExtendedSecretKeyword?: (keyword: ExtendedSecretKeywordId) => void;
}

export const KV_KEY_FESTIVAL_INVITE_SEEN_DAY = 'ambient.festival_invite_seen_day';
const KV_NAMESPACE_FESTIVAL_INVITE: StorageKvNamespace = 'theme';
const DEFAULT_FESTIVAL_DURATION_SEC = 7.5;
const DEFAULT_DROP_SHOWER_COUNT = 5;
const MAX_ACTIVE_FALLING_DROPS = 12;
const DROP_EXPIRY_GRACE_MS = 450;
const CARD_AUTO_DISMISS_MS = 5_200;
const EDGE_SAFE_LEFT_MIN_PCT = 5;
const EDGE_SAFE_LEFT_MAX_PCT = 16;
const EDGE_SAFE_RIGHT_MIN_PCT = 84;
const EDGE_SAFE_RIGHT_MAX_PCT = 95;

function formatNaturalDayKey(now: Date, festivalId: FestivalId): string {
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}:${festivalId}`;
}

/** 返回指定节日对应的兼容掉落物类型池（单一真相源委托给剧场插件注册表）。 */
export function dropKindsForFestival(festivalId: FestivalId): readonly FallingDropKind[] {
  const plugin = easterEggShowRegistry.getFestival(festivalId);
  if (!plugin || plugin.propPool.length === 0) {
    return ['gift'];
  }
  const seen = new Set<FallingDropKind>();
  const list: FallingDropKind[] = [];
  for (const spec of plugin.propPool) {
    if (!seen.has(spec.legacyKind)) {
      seen.add(spec.legacyKind);
      list.push(spec.legacyKind);
    }
  }
  return list;
}

/**
 * 双层分离的氛围背景（Layer A）与一次性彩蛋剧场（Layer B）响应式 Store：
 * - Layer A 持久化字段（`effect`、`intensity`、`festiveEasterEggsEnabled`）与 `ThemeStore` 单一归口同步；
 * - Layer B 一次性剧场状态（`activeShow`、`fallingDrops`、`commemorativeCard`）独立运行并具备有限时长自动停机，
 *   播放任意节日剧场或剧场口令时**绝不修改**用户 Layer A 常驻 `effect` 设置。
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
  lastSecretKeyword = $state<ExtendedSecretKeywordId | null>(null);

  /** Layer B：节日当天首次进入时的克制限定邀请胶囊状态（接受或关闭后当日落盘不再弹出）。 */
  pendingFestivalInvite = $state<PendingFestivalInvite | null>(null);
  /** Layer B：当前活跃的一次性彩蛋剧场状态（结束后自动归 `null`）。 */
  activeShow = $state<ActiveShowState | null>(null);
  /** 待画布消费的剧场指令队列。 */
  pendingTheaterCommands = $state<PendingTheaterCommand[]>([]);
  /** 非阻塞浮动纪念卡 / 声学冷知识卡状态（自动淡出或手动关闭）。 */
  commemorativeCard = $state<CommemorativeCardState | null>(null);

  private readonly themeStore?: ThemeStore;
  private readonly logs?: LogsStore;
  private readonly nowProvider: () => Date;
  private readonly rng: () => number;
  private readonly onDropOpened?: (result: OpenedDropResult) => void;
  private readonly onSecretKeywordCallback?: (keyword: SecretKeywordId) => void;
  private readonly onExtendedSecretKeywordCallback?: (keyword: ExtendedSecretKeywordId) => void;

  private transport: StudioTransport | null = null;
  private transportAttached = false;
  private inviteHydrated = false;
  private dropIdSeq = 0;
  private quoteCursor = 0;
  private burstSeq = 0;
  private showSeq = 0;
  private theaterCmdSeq = 0;
  private cardSeq = 0;
  private secretKeywordBuffer = '';
  private dropExpiryTimers = new Map<string, ReturnType<typeof setTimeout>>();
  private showExpiryTimer: ReturnType<typeof setTimeout> | null = null;
  private cardExpiryTimer: ReturnType<typeof setTimeout> | null = null;
  private seenInviteDayKeys = new Set<string>();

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
    this.onExtendedSecretKeywordCallback = options.onExtendedSecretKeyword;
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
    if (!enabled) {
      this.pendingFestivalInvite = null;
      if (this.previewFestivalOverride === null) {
        this.stopActiveShow();
      }
    } else {
      this.maybePrepareTodayFestivalInvite();
    }
  }

  /** 绑定宿主传输层并从 SQLite KV 水合当日节日邀请已读状态，零业务 localStorage。 */
  async attachTransport(transport: StudioTransport): Promise<void> {
    this.transport = transport;
    this.transportAttached = true;
    this.inviteHydrated = false;
    try {
      if (transport.storageGetKvNamespace) {
        const entries = await transport.storageGetKvNamespace(KV_NAMESPACE_FESTIVAL_INVITE);
        const found = entries.find((e) => e.key === KV_KEY_FESTIVAL_INVITE_SEEN_DAY);
        if (typeof found?.value === 'string' && found.value.trim().length > 0) {
          this.seenInviteDayKeys.add(found.value.trim());
        }
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      this.logs?.push('WARN', 'EASTER_EGG', `Failed to hydrate festival invite KV: ${msg}`);
    } finally {
      this.inviteHydrated = true;
    }
    this.maybePrepareTodayFestivalInvite();
  }

  /** 在设置页切换预览任意 15 个节日，不篡改持久化设置。 */
  setPreviewFestivalOverride(festival: FestivalId | null): void {
    this.previewFestivalOverride = festival;
  }

  refreshClock(now?: Date): void {
    this.clockNow = now ?? this.nowProvider();
  }

  /**
   * 仅在自然日首次进入且当天为 15 经典节日之一时激活克制邀请胶囊，
   * 绝不自动向主控台抛洒粒子或道具，亦不修改用户 Layer A 常驻 `effect`。
   */
  maybePrepareTodayFestivalInvite(now?: Date): boolean {
    if (!this.festiveEasterEggsEnabled) {
      this.pendingFestivalInvite = null;
      return false;
    }
    if (this.transportAttached && !this.inviteHydrated) {
      return false;
    }
    const current = now ?? this.nowProvider();
    this.clockNow = current;
    const todayFestival = resolveFestivalId(current);
    if (!todayFestival) {
      this.pendingFestivalInvite = null;
      return false;
    }
    const dayKey = formatNaturalDayKey(current, todayFestival);
    if (this.seenInviteDayKeys.has(dayKey)) {
      if (this.pendingFestivalInvite?.dayKey === dayKey) {
        this.pendingFestivalInvite = null;
      }
      return false;
    }
    if (this.pendingFestivalInvite?.dayKey === dayKey) {
      return false;
    }
    const plugin = easterEggShowRegistry.getFestival(todayFestival);
    this.pendingFestivalInvite = {
      festivalId: todayFestival,
      dayKey,
      accentHex: plugin?.accentHex ?? '#38bdf8',
    };
    return true;
  }

  /** 兼容入口：自然日首访仅激活克制节日邀请胶囊，废除开机自动突袭播放。 */
  maybeAutoTriggerTodayFestival(now?: Date): boolean {
    return this.maybePrepareTodayFestivalInvite(now);
  }

  /** 用户主动点击节日邀请胶囊：记录当日已读落盘并开启专属限定剧场。 */
  acceptFestivalInvite(): FallingDropItem[] {
    const invite = this.pendingFestivalInvite;
    if (!invite) return [];
    this.pendingFestivalInvite = null;
    this.markInviteDaySeen(invite.dayKey);
    return this.launchFestivalShow(invite.festivalId, {
      triggerSource: 'invite',
      propCount: 4,
    });
  }

  /** 用户关闭节日邀请胶囊：记录当日已读落盘，当日重启不再弹出。 */
  dismissFestivalInvite(): void {
    const invite = this.pendingFestivalInvite;
    if (!invite) return;
    this.pendingFestivalInvite = null;
    this.markInviteDaySeen(invite.dayKey);
  }

  /**
   * 启动一场完整的 3 幕有限时长节日彩蛋剧场（Layer B）并投放专属互动道具，
   * 绝不更改用户已选择的 Layer A 常驻氛围 `effect`。
   */
  launchFestivalShow(
    festivalId: FestivalId,
    options?: {
      propCount?: number;
      triggerSource?: 'manual' | 'keyword' | 'invite' | 'auto-daily';
    },
  ): FallingDropItem[] {
    const plugin = easterEggShowRegistry.getFestival(festivalId);
    const durationMs = Math.round((plugin?.durationSec ?? DEFAULT_FESTIVAL_DURATION_SEC) * 1000);
    const seq = ++this.showSeq;

    if (this.pendingFestivalInvite?.festivalId === festivalId) {
      const seenKey = this.pendingFestivalInvite.dayKey;
      this.pendingFestivalInvite = null;
      this.markInviteDaySeen(seenKey);
    }

    this.clearShowExpiryTimer();
    this.activeShow = {
      seq,
      showId: festivalId,
      festivalId,
      category: 'festival',
      act: 'opening',
      durationMs,
      accentHex: plugin?.accentHex ?? '#38bdf8',
      triggerSource: options?.triggerSource ?? 'manual',
    };
    this.enqueueTheaterCommand({ kind: 'start', showId: festivalId });

    this.showExpiryTimer = setTimeout(() => {
      if (this.activeShow?.seq === seq) {
        this.activeShow = null;
      }
      this.showExpiryTimer = null;
    }, durationMs + 350);

    const props = this.spawnShowProps(festivalId, options?.propCount ?? DEFAULT_DROP_SHOWER_COUNT);
    this.logs?.push(
      'INFO',
      'EASTER_EGG',
      `Festival theater launched (${festivalId}, ${durationMs}ms, props=${props.length})`,
    );
    return props;
  }

  /** 启动非节日一次性互动彩蛋剧场（如 Konami `overdrive` 或品牌徽章 5 连点 `badge-ripple`）。 */
  launchInteractiveShow(
    showId: InteractiveShowId,
    options?: { quoteIndex?: number },
  ): ActiveShowState | null {
    const plugin = easterEggShowRegistry.get(showId);
    if (!plugin) return null;
    const durationMs = Math.round(plugin.durationSec * 1000);
    const seq = ++this.showSeq;

    this.clearShowExpiryTimer();
    const nextShow: ActiveShowState = {
      seq,
      showId,
      festivalId: null,
      category: 'interactive',
      act: 'opening',
      durationMs,
      accentHex: plugin.accentHex,
      triggerSource: 'interactive',
    };
    this.activeShow = nextShow;
    this.enqueueTheaterCommand({ kind: 'start', showId });

    this.showExpiryTimer = setTimeout(() => {
      if (this.activeShow?.seq === seq) {
        this.activeShow = null;
      }
      this.showExpiryTimer = null;
    }, durationMs + 350);

    if (showId === 'badge-ripple' && options?.quoteIndex !== undefined) {
      this.showCommemorativeCard({
        source: 'badge',
        showId,
        festivalId: null,
        artworkId: null,
        quoteIndex: options.quoteIndex,
        keyword: null,
        accentHex: plugin.accentHex,
      });
    } else if (showId === 'overdrive') {
      this.showCommemorativeCard({
        source: 'overdrive',
        showId,
        festivalId: null,
        artworkId: null,
        quoteIndex: null,
        keyword: null,
        accentHex: plugin.accentHex,
      });
    }

    return nextShow;
  }

  /** 立即中止当前 Layer B 剧场并清空所有未点击互动道具，绝不影响 Layer A 常驻氛围。 */
  stopActiveShow(): void {
    this.clearShowExpiryTimer();
    this.activeShow = null;
    this.clearFallingDrops();
    this.enqueueTheaterCommand({ kind: 'stop' });
  }

  /** 由画布帧循环同步当前剧场幕次与自然谢幕状态。 */
  syncShowActFromEngine(act: ShowAct | null): void {
    if (!this.activeShow) return;
    if (act === null || act === 'idle') {
      this.clearShowExpiryTimer();
      this.activeShow = null;
      return;
    }
    if (this.activeShow.act !== act) {
      this.activeShow = { ...this.activeShow, act };
    }
  }

  consumePendingTheaterCommands(): PendingTheaterCommand[] {
    if (this.pendingTheaterCommands.length === 0) return [];
    const batch = this.pendingTheaterCommands;
    this.pendingTheaterCommands = [];
    return batch;
  }

  /**
   * 兼容入口：触发指定节日（或当前活跃节日，默认圣诞）的完整剧场演出与可点击互动道具，
   * 保持与历史 `triggerFestivalDropShower` 返回值完全一致。
   */
  triggerFestivalDropShower(
    festivalId?: FestivalId,
    count: number = DEFAULT_DROP_SHOWER_COUNT,
  ): FallingDropItem[] {
    const targetFestival: FestivalId = festivalId ?? this.activeFestival ?? 'christmas';
    return this.launchFestivalShow(targetFestival, {
      propCount: count,
      triggerSource: 'manual',
    });
  }

  /** 语义便捷入口：一键触发圣诞节剧场与礼盒互动。 */
  triggerChristmasGiftShower(count: number = DEFAULT_DROP_SHOWER_COUNT): FallingDropItem[] {
    return this.triggerFestivalDropShower('christmas', count);
  }

  /** 拆开/点亮任意节日互动道具：触发专属剧场点击爆破、更新计数、弹出非阻塞纪念卡并通知助教。 */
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
    this.enqueueTheaterCommand({
      kind: 'prop-burst',
      showId: target.festivalId,
      x: screenX,
      y: screenY,
    });

    const plugin = easterEggShowRegistry.getFestival(target.festivalId);
    this.showCommemorativeCard({
      source: 'prop',
      showId: target.festivalId,
      festivalId: target.festivalId,
      artworkId: target.artworkId,
      quoteIndex: target.quoteIndex,
      keyword: null,
      accentHex: plugin?.accentHex ?? '#38bdf8',
    });

    const result: OpenedDropResult = {
      dropId,
      festivalId: target.festivalId,
      kind: target.kind,
      artworkId: target.artworkId,
      quoteIndex: target.quoteIndex,
      openedDropCount: this.openedDropCount,
      triggerMascotHappy: true,
    };
    this.lastOpenedDrop = result;
    this.onDropOpened?.(result);
    this.logs?.push(
      'INFO',
      'EASTER_EGG',
      `Opened prop ${dropId} (${target.festivalId}/${target.artworkId}) -> quote #${target.quoteIndex + 1}`,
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

  dismissCommemorativeCard(): void {
    this.clearCardExpiryTimer();
    this.commemorativeCard = null;
  }

  /** 触发一次性星尘礼花爆破；若 `variant === 'overdrive'` 同步拉起 2.2s VDSF 全息频谱剧场。 */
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
    if (variant === 'overdrive') {
      this.launchInteractiveShow('overdrive');
    }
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

  /** 仅纯净监听模式静音停机双层特效与互动道具；遵循效果优先原则，绝不因 OS reduced-motion 静默降级。 */
  isEffectivelySuppressed(pureMonitorMode: boolean, _reducedMotion = false): boolean {
    return pureMonitorMode;
  }

  /** 判定全屏 Canvas 是否应当挂载（常驻关闭且无活跃剧场/礼花时严格返回 `false`，0 Canvas / 0 RAF）。 */
  isCanvasActive(pureMonitorMode: boolean, _reducedMotion = false): boolean {
    if (this.isEffectivelySuppressed(pureMonitorMode)) {
      return false;
    }
    return this.effect !== 'off' || this.pendingBurst !== null || this.activeShow !== null;
  }

  /**
   * 分类响应全部 10 个秘密口令：
   * - 常驻类（`snow` / `sakura` / `aurora`）：启用对应 Layer A 常驻背景 + 2s 柔光微风欢迎礼花；
   * - 剧场类（`xmas` / `gift` / `firework` / `lantern` / `moon` / `1024` / `bubble`）：
   *   仅触发 1 场 8–12s Layer B 节日剧场，**绝不修改**用户 Layer A 常驻 `effect`！
   */
  handleSecretKeyword(keyword: ExtendedSecretKeywordId): void {
    this.lastSecretKeyword = keyword;
    const meta = SECRET_KEYWORD_METADATA[keyword];

    if (meta.category === 'persistent' && meta.persistentEffect) {
      this.setEffect(meta.persistentEffect);
      this.triggerCelebrationBurst(undefined, undefined, 'celebration');
    } else if (meta.category === 'theater') {
      const targetFestival: FestivalId =
        meta.theaterFestival === 'active'
          ? (this.activeFestival ?? 'christmas')
          : (meta.theaterFestival ?? 'christmas');
      this.launchFestivalShow(targetFestival, { triggerSource: 'keyword' });
      this.triggerCelebrationBurst(
        undefined,
        undefined,
        targetFestival === 'christmas' ? 'gift' : 'festival',
        targetFestival,
      );
    }

    if (isCoreSecretKeyword(keyword)) {
      this.onSecretKeywordCallback?.(keyword);
    } else {
      const targetFestival =
        meta.category === 'theater' && meta.theaterFestival && meta.theaterFestival !== 'active'
          ? meta.theaterFestival
          : null;
      const accent = targetFestival
        ? (easterEggShowRegistry.getFestival(targetFestival)?.accentHex ?? '#38bdf8')
        : '#38bdf8';
      this.showCommemorativeCard({
        source: 'keyword',
        showId: targetFestival,
        festivalId: targetFestival,
        artworkId: null,
        quoteIndex: null,
        keyword,
        accentHex: accent,
      });
    }
    this.onExtendedSecretKeywordCallback?.(keyword);
    this.logs?.push(
      'INFO',
      'EASTER_EGG',
      `Secret keyword activated (${meta.category}): ${keyword}`,
    );
  }

  handleGlobalKeydown = (event: KeyboardEvent): ExtendedSecretKeywordId | null => {
    if (isEditableEventTarget(event.target)) {
      return null;
    }
    const { nextBuffer, matched } = advanceExtendedSecretKeywordBuffer(
      this.secretKeywordBuffer,
      event.key,
    );
    this.secretKeywordBuffer = nextBuffer;
    if (matched) {
      this.handleSecretKeyword(matched);
    }
    return matched;
  };

  destroy(): void {
    this.clearFallingDrops();
    this.clearShowExpiryTimer();
    this.clearCardExpiryTimer();
    this.pendingFestivalInvite = null;
    this.activeShow = null;
    this.pendingTheaterCommands = [];
    this.pendingBurst = null;
    this.commemorativeCard = null;
    this.secretKeywordBuffer = '';
    this.transport = null;
    this.transportAttached = false;
    this.inviteHydrated = false;
  }

  private markInviteDaySeen(dayKey: string): void {
    this.seenInviteDayKeys.add(dayKey);
    if (!this.transport?.storageSetKvEntry) return;
    void this.transport
      .storageSetKvEntry(KV_KEY_FESTIVAL_INVITE_SEEN_DAY, KV_NAMESPACE_FESTIVAL_INVITE, dayKey)
      .catch((err) => {
        const msg = err instanceof Error ? err.message : String(err);
        this.logs?.push('WARN', 'EASTER_EGG', `Failed to persist festival invite KV: ${msg}`);
      });
  }

  private spawnShowProps(festivalId: FestivalId, count: number): FallingDropItem[] {
    const plugin = easterEggShowRegistry.getFestival(festivalId);
    const propPool = plugin?.propPool ?? [];
    if (propPool.length === 0) return [];

    const safeCount = Math.max(1, Math.min(MAX_ACTIVE_FALLING_DROPS, Math.round(count)));
    const created: FallingDropItem[] = [];
    const startOffset = this.dropIdSeq;

    for (let i = 0; i < safeCount; i++) {
      const spec = propPool[(startOffset + i) % propPool.length];
      // 掉落道具优先分布于窗口左右边缘安全带（[5%, 16%] ∪ [84%, 95%]），绝不遮挡中央音量与核心控件。
      const onLeftEdge = i % 2 === 0;
      const sideIndex = Math.floor(i / 2);
      const sideCount = Math.max(1, Math.ceil((safeCount - (onLeftEdge ? 0 : 1)) / 2));
      const bandMin = onLeftEdge ? EDGE_SAFE_LEFT_MIN_PCT : EDGE_SAFE_RIGHT_MIN_PCT;
      const bandMax = onLeftEdge ? EDGE_SAFE_LEFT_MAX_PCT : EDGE_SAFE_RIGHT_MAX_PCT;
      const slotWidth = (bandMax - bandMin) / sideCount;
      const jitter = (this.rng() - 0.5) * slotWidth * 0.55;
      const rawX = bandMin + slotWidth * (sideIndex + 0.5) + jitter;
      const xPct = Math.round(Math.max(bandMin, Math.min(bandMax, rawX)) * 10) / 10;
      const startYPct =
        spec.trajectory === 'glide-arc'
          ? Math.round((14 + (i % 3) * 14 + this.rng() * 8) * 10) / 10
          : spec.trajectory === 'orbit-spin'
            ? Math.round((20 + (i % 3) * 18 + this.rng() * 10) * 10) / 10
            : 0;
      const durationMs = Math.round(
        spec.minDurationMs + this.rng() * (spec.maxDurationMs - spec.minDurationMs),
      );
      const quoteIndex = this.quoteCursor % SECRET_ACOUSTIC_QUOTE_COUNT;
      this.quoteCursor += 1;

      const id = `drop-${++this.dropIdSeq}`;
      const item: FallingDropItem = {
        id,
        festivalId,
        kind: spec.legacyKind,
        artworkId: spec.artworkId,
        trajectory: spec.trajectory,
        sizePx: spec.sizePx,
        xPct,
        startYPct,
        driftSeed: Math.round(this.rng() * 10_000) / 1_000,
        durationMs,
        quoteIndex,
        wobbleSnap: spec.wobbleSnapOnClick,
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
    return created;
  }

  private enqueueTheaterCommand(cmd: Omit<PendingTheaterCommand, 'seq'>): void {
    const next: PendingTheaterCommand = { ...cmd, seq: ++this.theaterCmdSeq };
    this.pendingTheaterCommands = [...this.pendingTheaterCommands.slice(-11), next];
  }

  private showCommemorativeCard(input: {
    source: CommemorativeCardState['source'];
    showId: ShowId | null;
    festivalId: FestivalId | null;
    artworkId: PropArtworkId | null;
    quoteIndex: number | null;
    keyword: ExtendedSecretKeywordId | null;
    accentHex: string;
  }): void {
    this.clearCardExpiryTimer();
    const seq = ++this.cardSeq;
    this.commemorativeCard = {
      seq,
      ...input,
      openedDropCount: this.openedDropCount,
    };
    this.cardExpiryTimer = setTimeout(() => {
      if (this.commemorativeCard?.seq === seq) {
        this.commemorativeCard = null;
      }
      this.cardExpiryTimer = null;
    }, CARD_AUTO_DISMISS_MS);
  }

  private clearDropTimer(dropId: string): void {
    const timer = this.dropExpiryTimers.get(dropId);
    if (timer !== undefined) {
      clearTimeout(timer);
      this.dropExpiryTimers.delete(dropId);
    }
  }

  private clearShowExpiryTimer(): void {
    if (this.showExpiryTimer !== null) {
      clearTimeout(this.showExpiryTimer);
      this.showExpiryTimer = null;
    }
  }

  private clearCardExpiryTimer(): void {
    if (this.cardExpiryTimer !== null) {
      clearTimeout(this.cardExpiryTimer);
      this.cardExpiryTimer = null;
    }
  }
}
