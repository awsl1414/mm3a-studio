import type { StudioWindowKind } from '../i18n';
import type { LogsStore } from '../stores/logs.svelte';
import { isTauriRuntime, normalizeCommandError, type StudioTransport } from '../transport';
import type { CommandError, NavSection } from '../types';
import {
  createDefaultOnboardingState,
  hasOnboardingUrlForceFlag,
  normalizeOnboardingState,
  shouldAutoOpenWelcome,
} from './registry';
import {
  ONBOARDING_KV_KEY,
  ONBOARDING_KV_NAMESPACE,
  ONBOARDING_SCHEMA_VERSION,
  type OnboardingChecklistId,
  type OnboardingGuideId,
  type OnboardingPersistedState,
  type OnboardingWelcomeStep,
} from './types';

export interface OnboardingStoreOptions {
  logs?: LogsStore;
  isOtaLocked?: () => boolean;
  isNativeTauri?: () => boolean;
  getUrlForceShow?: () => boolean;
}

/**
 * 全平台渐进式新手引导与功能探索状态 Store（Svelte 5 Runes）：
 * - 持久化完全复用宿主分级存储 L2 `app_kv_state`（`namespace: 'console'`, `key: 'onboarding.state.v1'`），
 *   零 Rust/DTO 扩容、自动纳入整库导入导出，并经 `studio://storage-changed` 在桌面多窗间实时同步；
 * - 写入失败时回滚乐观状态并写入诊断日志，绝不静默吞错。
 */
export class OnboardingStore {
  hydrated = $state(false);
  welcomeOpen = $state(false);
  welcomeStep = $state<OnboardingWelcomeStep>(0);
  checklistOpen = $state(false);

  welcomeCompleted = $state(false);
  welcomeDismissed = $state(false);
  dismissedGuides = $state<OnboardingGuideId[]>([]);
  completedChecklistIds = $state<OnboardingChecklistId[]>([]);
  mobileDockScrubLearned = $state(false);
  trayHintDismissed = $state(false);

  visitedSections = $state<NavSection[]>([]);
  hasCustomizedAppearance = $state(false);
  hasUsedDesktopExtras = $state(false);
  lastError = $state<CommandError | null>(null);

  dismissedGuideSet = $derived(new Set<OnboardingGuideId>(this.dismissedGuides));
  completedChecklistSet = $derived(new Set<OnboardingChecklistId>(this.completedChecklistIds));
  visitedSectionSet = $derived(new Set<NavSection>(this.visitedSections));
  dismissedGuideCount = $derived(this.dismissedGuides.length);

  private transport: StudioTransport | null = null;
  private windowKind: StudioWindowKind = 'main';
  private unlistenStorageChanged: (() => void) | null = null;
  private syncGeneration = 0;
  private reloadSeq = 0;
  private pendingWrites = 0;
  private deferredReload = false;
  private writeQueue: Promise<void> = Promise.resolve();
  private autoWelcomeEvaluated = false;

  private readonly logs?: LogsStore;
  private readonly isOtaLockedFn?: () => boolean;
  private readonly isNativeTauriFn?: () => boolean;
  private readonly getUrlForceShowFn?: () => boolean;

  constructor(options: OnboardingStoreOptions = {}) {
    this.logs = options.logs;
    this.isOtaLockedFn = options.isOtaLocked;
    this.isNativeTauriFn = options.isNativeTauri;
    this.getUrlForceShowFn = options.getUrlForceShow;
  }

  snapshotPersistedState(): OnboardingPersistedState {
    return {
      schemaVersion: ONBOARDING_SCHEMA_VERSION,
      welcomeCompleted: this.welcomeCompleted,
      welcomeDismissed: this.welcomeDismissed,
      dismissedGuides: [...this.dismissedGuides],
      completedChecklistIds: [...this.completedChecklistIds],
      mobileDockScrubLearned: this.mobileDockScrubLearned,
      trayHintDismissed: this.trayHintDismissed,
    };
  }

  private applyPersistedState(state: OnboardingPersistedState): void {
    this.welcomeCompleted = state.welcomeCompleted;
    this.welcomeDismissed = state.welcomeDismissed;
    this.dismissedGuides = [...state.dismissedGuides];
    this.completedChecklistIds = [...state.completedChecklistIds];
    this.mobileDockScrubLearned = state.mobileDockScrubLearned;
    this.trayHintDismissed = state.trayHintDismissed;
  }

  private recordError(action: string, err: unknown): CommandError {
    const normalized = normalizeCommandError(err);
    this.lastError = normalized;
    this.logs?.push('WARN', 'ONBOARDING', `${action} failed: ${normalized.message}`);
    return normalized;
  }

  async flushWrites(): Promise<void> {
    await this.writeQueue;
  }

  async attachTransport(
    transport: StudioTransport,
    windowKind: StudioWindowKind = 'main',
  ): Promise<void> {
    const gen = ++this.syncGeneration;
    this.windowKind = windowKind;
    this.autoWelcomeEvaluated = false;

    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }

    this.transport = transport;
    if (transport.subscribeStorageChanged) {
      const unsub = await transport.subscribeStorageChanged((event) => {
        if (gen !== this.syncGeneration) return;
        const isTargetKv =
          event.domain === 'all' ||
          (event.domain === 'kv_state' &&
            (!event.namespace || event.namespace === ONBOARDING_KV_NAMESPACE) &&
            (!event.key || event.key === ONBOARDING_KV_KEY));
        if (!isTargetKv) return;
        if (this.pendingWrites > 0) {
          this.deferredReload = true;
          return;
        }
        void this.reloadFromStorage();
      });
      if (gen !== this.syncGeneration) {
        unsub();
        return;
      }
      this.unlistenStorageChanged = unsub;
    }

    await this.reloadFromStorage();
    if (gen !== this.syncGeneration) return;
    this.hydrated = true;
    this.evaluateAutoWelcome();
  }

  async reloadFromStorage(): Promise<void> {
    const transport = this.transport;
    if (!transport?.storageGetKvNamespace) {
      this.lastError = null;
      return;
    }
    const gen = this.syncGeneration;
    const seq = ++this.reloadSeq;
    try {
      const entries = await transport.storageGetKvNamespace(ONBOARDING_KV_NAMESPACE);
      if (gen !== this.syncGeneration || seq !== this.reloadSeq) return;
      const found = entries.find((item) => item.key === ONBOARDING_KV_KEY);
      const next = normalizeOnboardingState(found?.value);
      this.applyPersistedState(next);
      this.lastError = null;
    } catch (err) {
      if (gen === this.syncGeneration && seq === this.reloadSeq) {
        this.recordError('reloadFromStorage', err);
      }
    }
  }

  evaluateAutoWelcome(): boolean {
    if (this.autoWelcomeEvaluated) return false;
    const shouldOpen = shouldAutoOpenWelcome({
      windowKind: this.windowKind,
      hydrated: this.hydrated,
      welcomeCompleted: this.welcomeCompleted,
      welcomeDismissed: this.welcomeDismissed,
      isOtaLocked: Boolean(this.isOtaLockedFn?.()),
      isNativeTauri: this.isNativeTauriFn ? this.isNativeTauriFn() : isTauriRuntime(),
      urlForceShow: this.getUrlForceShowFn ? this.getUrlForceShowFn() : hasOnboardingUrlForceFlag(),
    });
    this.autoWelcomeEvaluated = true;
    if (shouldOpen) {
      this.welcomeStep = 0;
      this.welcomeOpen = true;
    }
    return shouldOpen;
  }

  syncOtaLocked(locked: boolean): void {
    if (locked && this.welcomeOpen) {
      this.welcomeOpen = false;
    }
  }

  openWelcome(step: OnboardingWelcomeStep = 0): void {
    if (this.isOtaLockedFn?.()) return;
    this.checklistOpen = false;
    this.welcomeStep = step;
    this.welcomeOpen = true;
  }

  setWelcomeStep(step: OnboardingWelcomeStep): void {
    this.welcomeStep = step;
  }

  openChecklist(): void {
    this.welcomeOpen = false;
    this.checklistOpen = true;
  }

  closeChecklist(): void {
    this.checklistOpen = false;
  }

  setChecklistOpen(next: boolean): void {
    this.checklistOpen = next;
  }

  handleWelcomeOpenChange(next: boolean): void {
    if (next) {
      this.welcomeOpen = true;
      return;
    }
    if (this.welcomeOpen) {
      void this.dismissWelcome();
    }
  }

  private mutatePersisted(
    action: string,
    updater: (draft: OnboardingPersistedState) => OnboardingPersistedState,
  ): Promise<boolean> {
    const prev = this.snapshotPersistedState();
    const next = normalizeOnboardingState(updater(prev));
    this.applyPersistedState(next);

    const transport = this.transport;
    const setKv = transport?.storageSetKvEntry?.bind(transport);
    if (!setKv) {
      return Promise.resolve(true);
    }

    const gen = this.syncGeneration;
    this.pendingWrites += 1;
    const task = this.writeQueue
      .catch(() => undefined)
      .then(async () => {
        if (gen !== this.syncGeneration) return false;
        try {
          await setKv(ONBOARDING_KV_KEY, ONBOARDING_KV_NAMESPACE, next);
          if (gen === this.syncGeneration) {
            this.lastError = null;
          }
          return true;
        } catch (err) {
          if (gen === this.syncGeneration) {
            this.applyPersistedState(prev);
            this.recordError(action, err);
          }
          return false;
        } finally {
          if (gen === this.syncGeneration) {
            this.pendingWrites = Math.max(0, this.pendingWrites - 1);
            if (this.pendingWrites === 0 && this.deferredReload) {
              this.deferredReload = false;
              void this.reloadFromStorage();
            }
          }
        }
      });

    this.writeQueue = task.then(() => undefined);
    return task;
  }

  completeWelcome(): Promise<boolean> {
    this.welcomeOpen = false;
    return this.mutatePersisted('completeWelcome', (draft) => ({
      ...draft,
      welcomeCompleted: true,
      welcomeDismissed: true,
    }));
  }

  dismissWelcome(): Promise<boolean> {
    this.welcomeOpen = false;
    return this.mutatePersisted('dismissWelcome', (draft) => ({
      ...draft,
      welcomeDismissed: true,
    }));
  }

  dismissGuide(id: OnboardingGuideId): Promise<boolean> {
    if (this.dismissedGuideSet.has(id)) return Promise.resolve(true);
    return this.mutatePersisted(`dismissGuide(${id})`, (draft) => ({
      ...draft,
      dismissedGuides: [...draft.dismissedGuides, id],
      mobileDockScrubLearned: draft.mobileDockScrubLearned || id === 'mobile-dock-scrub-hint',
      trayHintDismissed: draft.trayHintDismissed || id === 'tray-first-use-hint',
    }));
  }

  markMobileDockScrubLearned(): Promise<boolean> {
    if (this.mobileDockScrubLearned && this.dismissedGuideSet.has('mobile-dock-scrub-hint')) {
      return Promise.resolve(true);
    }
    return this.dismissGuide('mobile-dock-scrub-hint');
  }

  markTrayHintDismissed(): Promise<boolean> {
    if (this.trayHintDismissed && this.dismissedGuideSet.has('tray-first-use-hint')) {
      return Promise.resolve(true);
    }
    return this.dismissGuide('tray-first-use-hint');
  }

  restoreAllGuides(): Promise<boolean> {
    return this.mutatePersisted('restoreAllGuides', (draft) => ({
      ...draft,
      dismissedGuides: [],
      mobileDockScrubLearned: false,
      trayHintDismissed: false,
    }));
  }

  toggleChecklistItem(id: OnboardingChecklistId): Promise<boolean> {
    return this.mutatePersisted(`toggleChecklistItem(${id})`, (draft) => {
      const exists = draft.completedChecklistIds.includes(id);
      return {
        ...draft,
        completedChecklistIds: exists
          ? draft.completedChecklistIds.filter((item) => item !== id)
          : [...draft.completedChecklistIds, id],
      };
    });
  }

  markSectionVisited(section: NavSection): void {
    if (this.visitedSectionSet.has(section)) return;
    this.visitedSections = [...this.visitedSections, section];
  }

  markAppearanceCustomized(): void {
    this.hasCustomizedAppearance = true;
  }

  markDesktopExtrasUsed(): void {
    this.hasUsedDesktopExtras = true;
  }

  applyDevState(
    patch: Partial<OnboardingPersistedState> & { openWelcome?: boolean },
  ): Promise<boolean> {
    const { openWelcome, ...persistedPatch } = patch;
    const promise = this.mutatePersisted('applyDevState', (draft) => ({
      ...draft,
      ...persistedPatch,
    }));
    if (typeof openWelcome === 'boolean') {
      this.welcomeOpen = openWelcome && !this.isOtaLockedFn?.();
      if (this.welcomeOpen) this.welcomeStep = 0;
    }
    return promise;
  }

  reset(): void {
    this.syncGeneration += 1;
    this.reloadSeq = 0;
    this.pendingWrites = 0;
    this.deferredReload = false;
    this.writeQueue = Promise.resolve();
    this.autoWelcomeEvaluated = false;
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
    this.transport = null;
    this.windowKind = 'main';
    this.hydrated = false;
    this.welcomeOpen = false;
    this.welcomeStep = 0;
    this.checklistOpen = false;
    this.visitedSections = [];
    this.hasCustomizedAppearance = false;
    this.hasUsedDesktopExtras = false;
    this.lastError = null;
    this.applyPersistedState(createDefaultOnboardingState());
  }

  destroy(): void {
    this.syncGeneration += 1;
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
    this.transport = null;
  }
}
