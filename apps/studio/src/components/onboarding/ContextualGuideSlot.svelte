<script lang="ts">
import { resolveActiveGuideForView } from '../../lib/onboarding/registry';
import type {
  OnboardingEvalContext,
  OnboardingGuideActionId,
  OnboardingGuideId,
  OnboardingViewId,
} from '../../lib/onboarding/types';
import { deviceStore, onboardingStore, otaStore } from '../../lib/stores';
import { glossaryStore } from '../../lib/stores/glossary.svelte';
import { nativeIosTabBarStore } from '../../lib/stores/native-ios-tabbar.svelte';
import { hasSameTrackFirmwareUpdate } from '../../lib/stores/ota.svelte';
import { useViewI18n } from '../../lib/view-active-context';
import CoachCard, { type CoachCardAction } from './CoachCard.svelte';

interface Props {
  view: OnboardingViewId;
  firmwareStep?: number;
  hasFirmwareUpdateBanner?: boolean;
}

let { view, firmwareStep = 1, hasFirmwareUpdateBanner }: Props = $props();

const viewI18n = useViewI18n();
let guidesCopy = $derived(viewI18n.m.onboarding.guides);
let isOtaLocked = $derived(otaStore.isOtaLocked || deviceStore.isOtaLocked);

let resolvedHasFirmwareUpdateBanner = $derived.by(() => {
  if (typeof hasFirmwareUpdateBanner === 'boolean') return hasFirmwareUpdateBanner;
  const snap = deviceStore.snapshot;
  return (
    !deviceStore.isPreviewMode &&
    !isOtaLocked &&
    hasSameTrackFirmwareUpdate(snap) &&
    Boolean(snap.firmwareUpdate.bundledReleaseTag)
  );
});

let evalCtx = $derived<OnboardingEvalContext>({
  hydrated: onboardingStore.hydrated && deviceStore.hydrated,
  isMobile: deviceStore.extendedPlatform.formFactor === 'mobile',
  isAndroid: deviceStore.extendedPlatform.os === 'android',
  isNativeIosTabBar: nativeIosTabBarStore.active,
  connected: deviceStore.isOnline,
  connectionPhase: deviceStore.connectionPhase,
  firmwareTrack: deviceStore.snapshot.firmwareTrack,
  linuxUsbDenied: Boolean(
    deviceStore.linuxUsbPermission?.supported &&
      deviceStore.linuxUsbPermission.state === 'permission_denied',
  ),
  isOtaLocked,
  hasFirmwareUpdateBanner: resolvedHasFirmwareUpdateBanner,
  hasFirmwareUpdateAvailable: Boolean(
    deviceStore.snapshot.firmwareUpdate.updateAvailable && !deviceStore.isPreviewMode,
  ),
  firmwareActiveStep: firmwareStep,
});

let activeGuide = $derived(
  resolveActiveGuideForView(view, evalCtx, onboardingStore.dismissedGuideSet),
);

function executeAction(actionId: OnboardingGuideActionId): void {
  if (isOtaLocked) return;
  if (actionId === 'retry_connect') {
    void deviceStore.refreshSnapshot();
  } else if (actionId === 'open_eq') {
    deviceStore.navigateSection('eq_community');
  } else if (actionId === 'open_welcome') {
    onboardingStore.openWelcome(0);
  } else if (actionId === 'open_firmware') {
    deviceStore.navigateSection('firmware');
  } else if (actionId === 'open_glossary_features') {
    glossaryStore.openModal('app_features');
  }
}

interface GuidePresentation {
  title?: string;
  body: string;
  steps?: readonly string[];
  actions: CoachCardAction[];
}

function resolveGuidePresentation(id: OnboardingGuideId): GuidePresentation {
  const g = guidesCopy;
  switch (id) {
    case 'console-disconnected-desktop':
      return {
        title: g.consoleDisconnectedDesktop.title,
        body: g.consoleDisconnectedDesktop.body,
        steps: g.consoleDisconnectedDesktop.steps,
        actions: [
          {
            id: 'retry_connect',
            label: g.consoleDisconnectedDesktop.retryAction,
            emphasis: 'primary',
            disabled: deviceStore.retryingConnection || isOtaLocked,
            onClick: () => executeAction('retry_connect'),
          },
          {
            id: 'open_eq',
            label: g.consoleDisconnectedDesktop.exploreEqAction,
            emphasis: 'secondary',
            disabled: isOtaLocked,
            onClick: () => executeAction('open_eq'),
          },
          {
            id: 'open_welcome',
            label: g.consoleDisconnectedDesktop.openWelcomeAction,
            emphasis: 'secondary',
            disabled: isOtaLocked,
            onClick: () => executeAction('open_welcome'),
          },
        ],
      };
    case 'console-stock-overview':
      return {
        title: g.consoleStockOverview.title,
        body: g.consoleStockOverview.body,
        actions: [
          {
            id: 'open_firmware',
            label: g.consoleStockOverview.firmwareAction,
            emphasis: 'primary',
            disabled: isOtaLocked,
            onClick: () => executeAction('open_firmware'),
          },
        ],
      };
    case 'console-everyday-tips':
      return {
        title: g.consoleEverydayTips.title,
        body: g.consoleEverydayTips.body,
        actions: [
          {
            id: 'open_glossary_features',
            label: g.consoleEverydayTips.glossaryAction,
            emphasis: 'secondary',
            onClick: () => executeAction('open_glossary_features'),
          },
        ],
      };
    case 'eq-workbench-tips':
      return {
        title: g.eqWorkbenchTips.title,
        body: evalCtx.isMobile ? g.eqWorkbenchTips.mobileBody : g.eqWorkbenchTips.desktopBody,
        actions: [
          {
            id: 'open_glossary_features',
            label: g.eqWorkbenchTips.glossaryAction,
            emphasis: 'secondary',
            onClick: () => executeAction('open_glossary_features'),
          },
        ],
      };
    case 'light-sleep-grouping-guide':
      return {
        title: g.lightSleepGrouping.title,
        body: g.lightSleepGrouping.body,
        actions: [],
      };
    case 'firmware-calm-overview':
      return {
        title: g.firmwareCalmOverview.title,
        body: g.firmwareCalmOverview.body,
        actions: [],
      };
    case 'automation-example-guide':
      return {
        title: g.automationExample.title,
        body: g.automationExample.body,
        actions: [],
      };
    case 'tray-first-use-hint':
      return {
        body: g.trayFirstUse.body,
        actions: [],
      };
    case 'mobile-dock-scrub-hint':
      return {
        body: evalCtx.isAndroid ? g.mobileDockScrub.textAndroid : g.mobileDockScrub.textDefault,
        actions: [],
      };
  }
}

let presentation = $derived(activeGuide ? resolveGuidePresentation(activeGuide.id) : null);
</script>

{#if activeGuide && presentation}
  <CoachCard
    guideId={activeGuide.id}
    tone={activeGuide.tone}
    title={presentation.title}
    body={presentation.body}
    steps={presentation.steps}
    actions={presentation.actions}
    dismissAriaLabel={guidesCopy.dismissAriaLabel}
    onDismiss={() => void onboardingStore.dismissGuide(activeGuide.id)}
  />
{/if}
