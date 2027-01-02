import type { StudioWindowKind } from '../i18n';
import {
  type ContextualGuideDescriptor,
  ONBOARDING_CHECKLIST_IDS,
  ONBOARDING_GUIDE_IDS,
  ONBOARDING_MAX_LIST_LEN,
  ONBOARDING_SCHEMA_VERSION,
  type OnboardingChecklistId,
  type OnboardingEvalContext,
  type OnboardingGuideId,
  type OnboardingPersistedState,
  type OnboardingViewId,
} from './types';

const VALID_GUIDE_ID_SET = new Set<string>(ONBOARDING_GUIDE_IDS);
const VALID_CHECKLIST_ID_SET = new Set<string>(ONBOARDING_CHECKLIST_IDS);

export function createDefaultOnboardingState(): OnboardingPersistedState {
  return {
    schemaVersion: ONBOARDING_SCHEMA_VERSION,
    welcomeCompleted: false,
    welcomeDismissed: false,
    dismissedGuides: [],
    completedChecklistIds: [],
    mobileDockScrubLearned: false,
    trayHintDismissed: false,
  };
}

function sanitizeIdList<T extends string>(raw: unknown, allowlist: ReadonlySet<string>): T[] {
  if (!Array.isArray(raw)) return [];
  const out: T[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (typeof item !== 'string') continue;
    if (!allowlist.has(item) || seen.has(item)) continue;
    seen.add(item);
    out.push(item as T);
    if (out.length >= ONBOARDING_MAX_LIST_LEN) break;
  }
  return out;
}

export function normalizeOnboardingState(raw: unknown): OnboardingPersistedState {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    return createDefaultOnboardingState();
  }
  const obj = raw as Record<string, unknown>;
  const dismissedGuides = sanitizeIdList<OnboardingGuideId>(
    obj.dismissedGuides,
    VALID_GUIDE_ID_SET,
  );
  const completedChecklistIds = sanitizeIdList<OnboardingChecklistId>(
    obj.completedChecklistIds,
    VALID_CHECKLIST_ID_SET,
  );
  const mobileDockScrubLearned =
    Boolean(obj.mobileDockScrubLearned) || dismissedGuides.includes('mobile-dock-scrub-hint');
  const trayHintDismissed =
    Boolean(obj.trayHintDismissed) || dismissedGuides.includes('tray-first-use-hint');

  if (mobileDockScrubLearned && !dismissedGuides.includes('mobile-dock-scrub-hint')) {
    dismissedGuides.push('mobile-dock-scrub-hint');
  }
  if (trayHintDismissed && !dismissedGuides.includes('tray-first-use-hint')) {
    dismissedGuides.push('tray-first-use-hint');
  }

  return {
    schemaVersion: ONBOARDING_SCHEMA_VERSION,
    welcomeCompleted: Boolean(obj.welcomeCompleted),
    welcomeDismissed: Boolean(obj.welcomeDismissed),
    dismissedGuides,
    completedChecklistIds,
    mobileDockScrubLearned,
    trayHintDismissed,
  };
}

/**
 * 全应用唯一正交情境引导注册表：
 * 每条引导声明其归属视图、优先级、视觉语调与严格情境守卫，确保单视图任意时刻至多展示 1 张引导卡。
 */
export const ONBOARDING_GUIDES: readonly ContextualGuideDescriptor[] = [
  {
    id: 'console-disconnected-desktop',
    view: 'console',
    priority: 10,
    tone: 'neutral',
    // 仅在真正进入 disconnected 态后呈现，避免冷启动 connecting/scanning 期间与连接状态冲突
    when: (ctx) =>
      !ctx.isMobile &&
      ctx.hydrated &&
      !ctx.connected &&
      ctx.connectionPhase === 'disconnected' &&
      !ctx.linuxUsbDenied &&
      !ctx.isOtaLocked,
    actions: [
      { id: 'retry_connect', emphasis: 'primary' },
      { id: 'open_eq', emphasis: 'secondary' },
      { id: 'open_welcome', emphasis: 'secondary' },
    ],
  },
  {
    id: 'console-stock-overview',
    view: 'console',
    priority: 20,
    tone: 'amber',
    when: (ctx) =>
      ctx.hydrated &&
      ctx.connected &&
      ctx.firmwareTrack === 'Stock125' &&
      !ctx.isOtaLocked &&
      !ctx.hasFirmwareUpdateBanner,
    actions: [{ id: 'open_firmware', emphasis: 'primary' }],
  },
  {
    id: 'console-everyday-tips',
    view: 'console',
    priority: 30,
    tone: 'cyan',
    when: (ctx) =>
      ctx.hydrated &&
      ctx.connected &&
      ctx.firmwareTrack !== 'Stock125' &&
      !ctx.isOtaLocked &&
      !ctx.hasFirmwareUpdateBanner,
    actions: [{ id: 'open_glossary_features', emphasis: 'secondary' }],
  },
  {
    id: 'eq-workbench-tips',
    view: 'eq_community',
    priority: 10,
    tone: 'cyan',
    when: (ctx) => ctx.hydrated && !ctx.isOtaLocked,
    actions: [{ id: 'open_glossary_features', emphasis: 'secondary' }],
  },
  {
    id: 'light-sleep-grouping-guide',
    view: 'light_sleep',
    priority: 10,
    tone: 'cyan',
    when: (ctx) => ctx.hydrated && !ctx.isOtaLocked,
    actions: [],
  },
  {
    id: 'firmware-calm-overview',
    view: 'firmware',
    priority: 10,
    tone: 'cyan',
    // 同轨固件更新提醒展示时主动让位，保证固件准备页顶部最多 1 条引导横幅
    when: (ctx) =>
      ctx.hydrated &&
      !ctx.isOtaLocked &&
      ctx.firmwareActiveStep === 1 &&
      !ctx.hasFirmwareUpdateAvailable,
    actions: [],
  },
  {
    id: 'automation-example-guide',
    view: 'automation',
    priority: 10,
    tone: 'cyan',
    when: (ctx) => ctx.hydrated && !ctx.isMobile && !ctx.isOtaLocked,
    actions: [],
  },
  {
    id: 'mobile-dock-scrub-hint',
    view: 'mobile_dock',
    priority: 10,
    tone: 'cyan',
    when: (ctx) => ctx.hydrated && ctx.isMobile && !ctx.isNativeIosTabBar && !ctx.isOtaLocked,
    actions: [],
  },
  {
    id: 'tray-first-use-hint',
    view: 'tray',
    priority: 10,
    tone: 'neutral',
    when: (ctx) => ctx.hydrated && !ctx.isOtaLocked,
    actions: [],
  },
];

export function resolveActiveGuideForView(
  view: OnboardingViewId,
  ctx: OnboardingEvalContext,
  dismissedGuides: ReadonlySet<OnboardingGuideId> | readonly OnboardingGuideId[],
): ContextualGuideDescriptor | null {
  if (ctx.isOtaLocked) return null;
  const dismissedSet =
    dismissedGuides instanceof Set ? dismissedGuides : new Set<OnboardingGuideId>(dismissedGuides);
  const candidates = ONBOARDING_GUIDES.filter((g) => g.view === view).sort(
    (a, b) => a.priority - b.priority,
  );
  for (const guide of candidates) {
    if (!guide.when(ctx)) continue;
    if (dismissedSet.has(guide.id)) continue;
    return guide;
  }
  return null;
}

export interface AutoOpenWelcomeParams {
  windowKind: StudioWindowKind;
  hydrated: boolean;
  welcomeCompleted: boolean;
  welcomeDismissed: boolean;
  isOtaLocked: boolean;
  isNativeTauri: boolean;
  urlForceShow: boolean;
}

export function shouldAutoOpenWelcome(params: AutoOpenWelcomeParams): boolean {
  if (params.windowKind !== 'main') return false;
  if (!params.hydrated) return false;
  if (params.welcomeCompleted || params.welcomeDismissed) return false;
  if (params.isOtaLocked) return false;
  return params.isNativeTauri || params.urlForceShow;
}

export function hasOnboardingUrlForceFlag(search?: string): boolean {
  const rawSearch =
    typeof search === 'string'
      ? search
      : typeof window !== 'undefined'
        ? window.location.search
        : '';
  if (!rawSearch) return false;
  try {
    const params = new URLSearchParams(rawSearch);
    const val = params.get('mm3a_onboarding');
    return val === '1' || val === 'true';
  } catch {
    return false;
  }
}
