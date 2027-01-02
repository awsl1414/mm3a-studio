import type {
  ChecklistEvalContext,
  ChecklistItemDescriptor,
  OnboardingChecklistId,
  ResolvedChecklistItem,
} from './types';

export const ONBOARDING_CHECKLIST_ITEMS: readonly ChecklistItemDescriptor[] = [
  {
    id: 'connect_speaker',
    targetSection: 'console',
    isAutoCompleted: (ctx) => ctx.isOnline,
  },
  {
    id: 'try_eq_or_community',
    targetSection: 'eq_community',
    isAutoCompleted: (ctx) => ctx.hasEqActivity,
  },
  {
    id: 'customize_device_prefs',
    targetSection: 'light_sleep',
    isAutoCompleted: (ctx) => ctx.visitedSections.has('light_sleep'),
  },
  {
    id: 'learn_firmware_tracks',
    targetSection: 'firmware',
    isAutoCompleted: (ctx) =>
      ctx.firmwareTrack !== 'Stock125' || ctx.visitedSections.has('firmware'),
  },
  {
    id: 'explore_desktop_extras',
    desktopOnly: true,
    targetSection: 'automation',
    isAutoCompleted: (ctx) => ctx.hasUsedDesktopExtras || ctx.visitedSections.has('automation'),
  },
  {
    id: 'personalize_appearance',
    targetSection: 'settings',
    isAutoCompleted: (ctx) => ctx.hasCustomizedAppearance,
  },
];

export function resolveChecklistItems(
  ctx: ChecklistEvalContext,
  completedIds: ReadonlySet<OnboardingChecklistId> | readonly OnboardingChecklistId[],
): ResolvedChecklistItem[] {
  const manualSet =
    completedIds instanceof Set ? completedIds : new Set<OnboardingChecklistId>(completedIds);
  const items: ResolvedChecklistItem[] = [];
  for (const desc of ONBOARDING_CHECKLIST_ITEMS) {
    if (desc.desktopOnly && !ctx.supportsTray) continue;
    const autoCompleted = desc.isAutoCompleted(ctx);
    items.push({
      id: desc.id,
      targetSection: desc.targetSection,
      autoCompleted,
      completed: autoCompleted || manualSet.has(desc.id),
    });
  }
  return items;
}
