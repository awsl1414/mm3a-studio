import type {
  CommandError,
  OtaPreflightDto,
  OtaStatusDto,
  OtaTargetProfile,
  PatchFotInspectDto,
} from '../types';
import {
  type FotPrecheckResult,
  isOtaPhaseActive,
  OTA_SAFETY_STEP_COUNT,
  type PreparedFirmwareSource,
} from './ota-helpers';

export type OtaWizardStep = 1 | 2 | 3;

export interface OtaWizardInputs {
  readonly isMobileFormFactor: boolean;
  readonly selectedTarget: OtaTargetProfile;
  readonly fotCheck: FotPrecheckResult | null;
  readonly inspectedPatch: PatchFotInspectDto | null;
  readonly preparedSource: PreparedFirmwareSource | null;
  readonly xresSilentPack: boolean;
  readonly activeFotPath: string;
  readonly preflight: OtaPreflightDto | null;
  readonly isRunningPreflight: boolean;
  readonly lastPreflightError: CommandError | null;
  readonly checklist: readonly boolean[];
  readonly otaProgress: OtaStatusDto;
  readonly isFlashing: boolean;
  readonly otaLinkKey: string;
  readonly pendingPostOtaLinkReset?: boolean;
}

export interface OtaWizardState {
  readonly activeStep: OtaWizardStep;
  readonly lastAutoPreflightKey: string;
}

export interface OtaWizardStepDescriptor {
  readonly stepNum: OtaWizardStep;
  readonly disabled: boolean;
  readonly done: boolean;
}

export interface OtaWizardDerived {
  readonly isOtaLocked: boolean;
  readonly keepStep3VisibleForResult: boolean;
  readonly detectedPatchProfile: OtaTargetProfile | null;
  readonly profileMismatch: boolean;
  readonly silentPackOutOfSync: boolean;
  readonly step1Ready: boolean;
  readonly step2Ready: boolean;
  readonly step3Ready: boolean;
  readonly remainingSafetyChecks: number;
  readonly canEnterStep2: boolean;
  readonly canEnterStep3: boolean;
  /** 统一桌面与移动双端的最终刷机门禁（强约束 step1Ready + step2Ready + !profileMismatch + step3Ready + !isOtaLocked）。 */
  readonly canStartFlash: boolean;
  readonly preflightAutoKey: string;
  readonly steps: readonly [
    OtaWizardStepDescriptor,
    OtaWizardStepDescriptor,
    OtaWizardStepDescriptor,
  ];
  readonly showStep1: boolean;
  readonly showStep2: boolean;
  readonly showStep3: boolean;
}

export type OtaWizardEvent =
  | { readonly type: 'select_step'; readonly step: OtaWizardStep }
  | { readonly type: 'reconcile_inputs' }
  | { readonly type: 'mark_auto_preflight_attempted'; readonly key: string }
  | { readonly type: 'reset_auto_preflight' };

export interface OtaWizardTransitionResult {
  readonly state: OtaWizardState;
  readonly derived: OtaWizardDerived;
  readonly shouldRunAutoPreflight: boolean;
  readonly shouldClearPreflightError: boolean;
}

export function createInitialOtaWizardState(): OtaWizardState {
  return {
    activeStep: 1,
    lastAutoPreflightKey: '',
  };
}

function buildPreflightAutoKey(inputs: OtaWizardInputs, step1Ready: boolean): string {
  if (!step1Ready || !inputs.activeFotPath) return '';
  return [
    inputs.activeFotPath,
    inputs.preparedSource ?? '',
    inputs.inspectedPatch?.sha256 ?? '',
    inputs.inspectedPatch?.xresSilentPack ? '1' : '0',
    inputs.otaLinkKey,
  ].join('::');
}

function detectPatchProfile(inputs: OtaWizardInputs): OtaTargetProfile | null {
  if (inputs.inspectedPatch?.valid && inputs.inspectedPatch.detectedProfile !== 'unknown') {
    return inputs.inspectedPatch.detectedProfile;
  }
  return null;
}

export function deriveOtaWizard(
  inputs: OtaWizardInputs,
  activeStep: OtaWizardStep,
): OtaWizardDerived {
  const isOtaLocked =
    inputs.isFlashing ||
    isOtaPhaseActive(inputs.otaProgress.phase) ||
    inputs.otaProgress.holdRemainingMs > 0;
  const step1Ready = Boolean(inputs.fotCheck?.valid || inputs.inspectedPatch?.valid);
  const step2Ready = Boolean(inputs.preflight?.ready);
  const checkedCount = inputs.checklist.slice(0, OTA_SAFETY_STEP_COUNT).filter(Boolean).length;
  const remainingSafetyChecks = Math.max(0, OTA_SAFETY_STEP_COUNT - checkedCount);
  const step3Ready = remainingSafetyChecks === 0;
  const detectedPatchProfile = detectPatchProfile(inputs);
  const profileMismatch =
    detectedPatchProfile !== null && detectedPatchProfile !== inputs.selectedTarget;
  const silentPackOutOfSync =
    inputs.selectedTarget !== 'stock-1.2.5' &&
    Boolean(inputs.inspectedPatch?.valid) &&
    inputs.preparedSource !== 'local_import' &&
    Boolean(inputs.inspectedPatch?.xresSilentPack) !== inputs.xresSilentPack;
  // 终态（完成/失败/预览模拟）且前置镜像仍匹配时，断连不将用户踢离步骤 3，确保恢复指引可见。
  const hasTerminalResult =
    inputs.otaProgress.phase === 'completed' ||
    inputs.otaProgress.phase === 'failed' ||
    inputs.otaProgress.phase === 'preview_simulated';
  const keepStep3VisibleForResult =
    hasTerminalResult && step1Ready && !profileMismatch && !silentPackOutOfSync;
  const isOtaCompleted = inputs.otaProgress.phase === 'completed';
  const canEnterStep2 = step1Ready && !profileMismatch && !silentPackOutOfSync && !isOtaLocked;
  const canEnterStep3 =
    step1Ready && step2Ready && !profileMismatch && !silentPackOutOfSync && !isOtaLocked;
  const canStartFlash =
    step1Ready &&
    step2Ready &&
    !profileMismatch &&
    !silentPackOutOfSync &&
    step3Ready &&
    !isOtaLocked &&
    !isOtaCompleted &&
    !inputs.pendingPostOtaLinkReset;
  const preflightAutoKey = buildPreflightAutoKey(inputs, step1Ready);

  return {
    isOtaLocked,
    keepStep3VisibleForResult,
    detectedPatchProfile,
    profileMismatch,
    silentPackOutOfSync,
    step1Ready,
    step2Ready,
    step3Ready,
    remainingSafetyChecks,
    canEnterStep2,
    canEnterStep3,
    canStartFlash,
    preflightAutoKey,
    steps: [
      { stepNum: 1, disabled: isOtaLocked, done: step1Ready && !silentPackOutOfSync },
      { stepNum: 2, disabled: isOtaLocked || !canEnterStep2, done: step2Ready },
      { stepNum: 3, disabled: isOtaLocked || !canEnterStep3, done: step3Ready },
    ],
    showStep1: inputs.isMobileFormFactor || activeStep === 1,
    showStep2:
      activeStep === 2 || (inputs.isMobileFormFactor && (step1Ready || Boolean(inputs.preflight))),
    showStep3: inputs.isMobileFormFactor || activeStep === 3,
  };
}

function clampActiveStep(requested: OtaWizardStep, derived: OtaWizardDerived): OtaWizardStep {
  if (derived.isOtaLocked) return 3;
  if (requested > 1 && !derived.step1Ready) return 1;
  if (requested === 3 && derived.keepStep3VisibleForResult) return 3;
  if (
    requested === 3 &&
    (!derived.step2Ready || derived.profileMismatch || derived.silentPackOutOfSync)
  ) {
    return 2;
  }
  if (requested === 2 && (derived.profileMismatch || derived.silentPackOutOfSync)) return 1;
  return requested;
}

export function transitionOtaWizard(
  state: OtaWizardState,
  event: OtaWizardEvent,
  inputs: OtaWizardInputs,
): OtaWizardTransitionResult {
  const baseDerived = deriveOtaWizard(inputs, state.activeStep);

  if (event.type === 'select_step') {
    if (baseDerived.isOtaLocked) {
      const lockedState: OtaWizardState = { ...state, activeStep: 3 };
      return {
        state: lockedState,
        derived: deriveOtaWizard(inputs, 3),
        shouldRunAutoPreflight: false,
        shouldClearPreflightError: false,
      };
    }
    const targetDesc = baseDerived.steps[event.step - 1];
    const nextStep = targetDesc.disabled ? state.activeStep : event.step;
    const nextState: OtaWizardState = { ...state, activeStep: nextStep };
    return {
      state: nextState,
      derived: deriveOtaWizard(inputs, nextStep),
      shouldRunAutoPreflight: false,
      shouldClearPreflightError: false,
    };
  }

  if (event.type === 'mark_auto_preflight_attempted') {
    const nextState: OtaWizardState = { ...state, lastAutoPreflightKey: event.key };
    return {
      state: nextState,
      derived: baseDerived,
      shouldRunAutoPreflight: false,
      shouldClearPreflightError: false,
    };
  }

  if (event.type === 'reset_auto_preflight') {
    const nextState: OtaWizardState = { ...state, lastAutoPreflightKey: '' };
    return {
      state: nextState,
      derived: baseDerived,
      shouldRunAutoPreflight: false,
      shouldClearPreflightError: true,
    };
  }

  const nextStep = clampActiveStep(state.activeStep, baseDerived);
  const key = baseDerived.preflightAutoKey;
  let lastAutoPreflightKey = state.lastAutoPreflightKey;
  let shouldClearPreflightError = false;

  if (!key) {
    if (lastAutoPreflightKey) lastAutoPreflightKey = '';
    if (inputs.lastPreflightError) shouldClearPreflightError = true;
  } else if (lastAutoPreflightKey && lastAutoPreflightKey !== key) {
    lastAutoPreflightKey = '';
    shouldClearPreflightError = true;
  }

  // 终态展示期间不主动触发预检（runPreflight 会重置终态进度，冲掉完成后的蓝灯长按指引）。
  const shouldInspect =
    nextStep === 2 || (inputs.isMobileFormFactor && !baseDerived.keepStep3VisibleForResult);
  const shouldRunAutoPreflight =
    Boolean(key) &&
    shouldInspect &&
    !baseDerived.profileMismatch &&
    !baseDerived.silentPackOutOfSync &&
    !inputs.preflight &&
    !inputs.isRunningPreflight &&
    !baseDerived.isOtaLocked &&
    (!inputs.lastPreflightError || shouldClearPreflightError) &&
    lastAutoPreflightKey !== key;

  const nextState: OtaWizardState = {
    activeStep: nextStep,
    lastAutoPreflightKey,
  };
  return {
    state: nextState,
    derived: deriveOtaWizard(inputs, nextStep),
    shouldRunAutoPreflight,
    shouldClearPreflightError,
  };
}
