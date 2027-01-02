import type { ConnectionPhase, FirmwareTrack, NavSection } from '../types';

export const ONBOARDING_KV_NAMESPACE = 'console' as const;
export const ONBOARDING_KV_KEY = 'onboarding.state.v1' as const;
export const ONBOARDING_SCHEMA_VERSION = 1 as const;
export const ONBOARDING_MAX_LIST_LEN = 32;

export const ONBOARDING_GUIDE_IDS = [
  'console-disconnected-desktop',
  'console-stock-overview',
  'console-everyday-tips',
  'eq-workbench-tips',
  'light-sleep-grouping-guide',
  'automation-example-guide',
  'mobile-dock-scrub-hint',
  'tray-first-use-hint',
] as const;

export type OnboardingGuideId = (typeof ONBOARDING_GUIDE_IDS)[number];

export type OnboardingViewId =
  'console' | 'eq_community' | 'light_sleep' | 'firmware' | 'automation' | 'mobile_dock' | 'tray';

export const ONBOARDING_CHECKLIST_IDS = [
  'connect_speaker',
  'try_eq_or_community',
  'customize_device_prefs',
  'learn_firmware_tracks',
  'explore_desktop_extras',
  'personalize_appearance',
] as const;

export type OnboardingChecklistId = (typeof ONBOARDING_CHECKLIST_IDS)[number];

export type OnboardingGuideActionId =
  'retry_connect' | 'open_eq' | 'open_welcome' | 'open_firmware' | 'open_glossary_features';

export type OnboardingGuideTone = 'cyan' | 'amber' | 'neutral';

export type OnboardingWelcomeStep = 0 | 1 | 2;

export interface OnboardingPersistedState {
  schemaVersion: 1;
  welcomeCompleted: boolean;
  welcomeDismissed: boolean;
  dismissedGuides: OnboardingGuideId[];
  completedChecklistIds: OnboardingChecklistId[];
  mobileDockScrubLearned: boolean;
  trayHintDismissed: boolean;
}

export interface OnboardingEvalContext {
  hydrated: boolean;
  isMobile: boolean;
  isAndroid: boolean;
  isNativeIosTabBar: boolean;
  connected: boolean;
  connectionPhase: ConnectionPhase;
  firmwareTrack: FirmwareTrack;
  linuxUsbDenied: boolean;
  isOtaLocked: boolean;
  hasFirmwareUpdateBanner: boolean;
  hasFirmwareUpdateAvailable: boolean;
  hasBluetoothAdvisory?: boolean;
  hasViewBanner?: boolean;
  firmwareActiveStep?: number;
}

export interface ContextualGuideActionSpec {
  id: OnboardingGuideActionId;
  emphasis: 'primary' | 'secondary';
}

export interface ContextualGuideDescriptor {
  id: OnboardingGuideId;
  view: OnboardingViewId;
  priority: number;
  tone: OnboardingGuideTone;
  when: (ctx: OnboardingEvalContext) => boolean;
  actions: readonly ContextualGuideActionSpec[];
}

export interface ChecklistEvalContext {
  supportsTray: boolean;
  isOnline: boolean;
  firmwareTrack: FirmwareTrack;
  hasEqActivity: boolean;
  visitedSections: ReadonlySet<NavSection>;
  hasCustomizedAppearance: boolean;
  hasUsedDesktopExtras: boolean;
}

export interface ChecklistItemDescriptor {
  id: OnboardingChecklistId;
  desktopOnly?: boolean;
  targetSection: NavSection;
  isAutoCompleted: (ctx: ChecklistEvalContext) => boolean;
}

export interface ResolvedChecklistItem {
  id: OnboardingChecklistId;
  targetSection: NavSection;
  completed: boolean;
  autoCompleted: boolean;
}
