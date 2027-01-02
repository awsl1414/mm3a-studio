// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { FOT_CONSTANTS } from '../constants';
import {
  createInitialOtaWizardState,
  deriveOtaWizard,
  type OtaWizardInputs,
  type OtaWizardStep,
  transitionOtaWizard,
} from '../stores/ota-wizard-machine';
import type { OtaPreflightDto, OtaStatusDto, PatchFotInspectDto } from '../types';

function makeIdleOta(phase: OtaStatusDto['phase'] = 'idle', holdRemainingMs = 0): OtaStatusDto {
  return {
    phase,
    blocksSent: phase === 'idle' ? 0 : 10,
    totalBlocks: FOT_CONSTANTS.BLOCKS,
    minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
    holdRemainingMs,
    lastError: null,
  };
}

function makeInspect(
  detectedProfile: PatchFotInspectDto['detectedProfile'] = 'v2-full',
  valid = true,
): PatchFotInspectDto {
  return {
    valid,
    fileName: 'mm3a-v2-full.fot',
    path: '/tmp/mm3a-v2-full.fot',
    sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
    sha256: 'abc123',
    romProductId: '0x1234',
    bootTag: 'MM3A',
    crcValid: valid,
    magicValid: valid,
    rejectionReason: valid ? null : 'invalid_magic',
    detectedProfile,
    xresSilentPack: false,
  };
}

function makePreflight(ready: boolean): OtaPreflightDto {
  return {
    ready,
    fotPath: '/tmp/mm3a-v2-full.fot',
    bleConnected: ready,
    usbDisconnected: ready,
    gaiaCoreVerified: ready,
    batteryOrAcStable: ready,
    fotVerified: true,
    checks: [],
    blockingReason: ready ? null : 'usb_still_connected',
    warnings: [],
  };
}

function makeInputs(overrides: Partial<OtaWizardInputs> = {}): OtaWizardInputs {
  return {
    isMobileFormFactor: false,
    selectedTarget: 'v2-full',
    fotCheck: null,
    inspectedPatch: makeInspect('v2-full'),
    preparedSource: 'auto_cache',
    xresSilentPack: false,
    activeFotPath: '/tmp/mm3a-v2-full.fot',
    preflight: makePreflight(true),
    isRunningPreflight: false,
    lastPreflightError: null,
    checklist: [true, true, true, true, true],
    otaProgress: makeIdleOta('idle'),
    isFlashing: false,
    otaLinkKey: '1|ble|Bluetooth|Stock125|0',
    ...overrides,
  };
}

describe('ota-wizard-machine 状态机全矩阵（桌面 + 移动）', () => {
  it.each([false, true])(
    '统一双端门禁：isMobileFormFactor=%s 时预检失败或档位不匹配强制 canStartFlash=false',
    (isMobileFormFactor) => {
      const readyInputs = makeInputs({ isMobileFormFactor });
      expect(deriveOtaWizard(readyInputs, 3).canStartFlash).toBe(true);

      const preflightMissing = makeInputs({ isMobileFormFactor, preflight: null });
      expect(deriveOtaWizard(preflightMissing, 3).canStartFlash).toBe(false);

      const preflightBlocked = makeInputs({ isMobileFormFactor, preflight: makePreflight(false) });
      expect(deriveOtaWizard(preflightBlocked, 3).canStartFlash).toBe(false);

      const mismatch = makeInputs({
        isMobileFormFactor,
        selectedTarget: 'v2-full',
        inspectedPatch: makeInspect('v2-lite'),
      });
      expect(deriveOtaWizard(mismatch, 3).profileMismatch).toBe(true);
      expect(deriveOtaWizard(mismatch, 3).canStartFlash).toBe(false);

      const unchecked = makeInputs({
        isMobileFormFactor,
        checklist: [true, true, true, true, false],
      });
      expect(deriveOtaWizard(unchecked, 3).remainingSafetyChecks).toBe(1);
      expect(deriveOtaWizard(unchecked, 3).canStartFlash).toBe(false);

      const noFot = makeInputs({
        isMobileFormFactor,
        fotCheck: null,
        inspectedPatch: null,
        activeFotPath: '',
      });
      expect(deriveOtaWizard(noFot, 3).canStartFlash).toBe(false);
    },
  );

  it.each([
    { phase: 'handshaking' as const, holdMs: 0, isFlashing: false },
    { phase: 'streaming' as const, holdMs: 0, isFlashing: false },
    { phase: 'post_commit_hold' as const, holdMs: 4_500, isFlashing: false },
    { phase: 'post_commit_hold' as const, holdMs: 0, isFlashing: false },
    { phase: 'idle' as const, holdMs: 0, isFlashing: true },
  ])(
    'OTA 锁定态（phase=$phase hold=$holdMs flashing=$isFlashing）免疫一切退回事件并死锁 Step 3',
    ({ phase, holdMs, isFlashing }) => {
      const inputs = makeInputs({
        otaProgress: makeIdleOta(phase, holdMs),
        isFlashing,
      });
      const initial = createInitialOtaWizardState();
      const reconciled = transitionOtaWizard(initial, { type: 'reconcile_inputs' }, inputs);
      expect(reconciled.state.activeStep).toBe(3);
      expect(reconciled.derived.isOtaLocked).toBe(true);
      expect(reconciled.derived.canStartFlash).toBe(false);
      expect(reconciled.derived.steps.every((s) => s.disabled)).toBe(true);
      expect(reconciled.shouldRunAutoPreflight).toBe(false);

      for (const targetStep of [1, 2, 3] as OtaWizardStep[]) {
        const res = transitionOtaWizard(
          reconciled.state,
          { type: 'select_step', step: targetStep },
          inputs,
        );
        expect(res.state.activeStep).toBe(3);
      }
    },
  );

  it('前置失效时确定性回退：USB 切源导致 preflight 失效回 Step 2；清空镜像回 Step 1', () => {
    const step3State = { ...createInitialOtaWizardState(), activeStep: 3 as OtaWizardStep };

    const usbReplugged = makeInputs({ preflight: makePreflight(false) });
    const backTo2 = transitionOtaWizard(step3State, { type: 'reconcile_inputs' }, usbReplugged);
    expect(backTo2.state.activeStep).toBe(2);

    const mismatch = makeInputs({
      selectedTarget: 'v2-full',
      inspectedPatch: makeInspect('v2-lite'),
    });
    const backTo1OnMismatch = transitionOtaWizard(
      { ...createInitialOtaWizardState(), activeStep: 2 },
      { type: 'reconcile_inputs' },
      mismatch,
    );
    expect(backTo1OnMismatch.state.activeStep).toBe(1);

    const clearedFot = makeInputs({ fotCheck: null, inspectedPatch: null, activeFotPath: '' });
    const backTo1 = transitionOtaWizard(step3State, { type: 'reconcile_inputs' }, clearedFot);
    expect(backTo1.state.activeStep).toBe(1);
  });

  it('自动预检去重键：同拓扑+镜像仅触发一次；变拓扑或换镜像清空错误并允许重跑', () => {
    const baseInputs = makeInputs({ preflight: null, isMobileFormFactor: false });
    const s0 = { ...createInitialOtaWizardState(), activeStep: 2 as OtaWizardStep };

    const first = transitionOtaWizard(s0, { type: 'reconcile_inputs' }, baseInputs);
    expect(first.shouldRunAutoPreflight).toBe(true);
    const key1 = first.derived.preflightAutoKey;

    const marked = transitionOtaWizard(
      first.state,
      { type: 'mark_auto_preflight_attempted', key: key1 },
      baseInputs,
    );
    const duplicate = transitionOtaWizard(marked.state, { type: 'reconcile_inputs' }, baseInputs);
    expect(duplicate.shouldRunAutoPreflight).toBe(false);

    const failedSameKey = transitionOtaWizard(
      marked.state,
      { type: 'reconcile_inputs' },
      {
        ...baseInputs,
        lastPreflightError: {
          code: 'OTA_PREFLIGHT_FAILED',
          message: 'usb connected',
          recoverable: true,
        },
      },
    );
    expect(failedSameKey.shouldRunAutoPreflight).toBe(false);
    expect(failedSameKey.shouldClearPreflightError).toBe(false);

    const topologyChanged = transitionOtaWizard(
      marked.state,
      { type: 'reconcile_inputs' },
      {
        ...baseInputs,
        otaLinkKey: '1|usb|Usb|Stock125|0',
        lastPreflightError: {
          code: 'OTA_PREFLIGHT_FAILED',
          message: 'usb connected',
          recoverable: true,
        },
      },
    );
    expect(topologyChanged.shouldClearPreflightError).toBe(true);
    expect(topologyChanged.shouldRunAutoPreflight).toBe(true);
  });

  it('移动端在 Step 1 就绪时自动请求预检且始终同屏渲染 Step 1/2/3', () => {
    const mobileInputs = makeInputs({
      isMobileFormFactor: true,
      preflight: null,
    });
    const res = transitionOtaWizard(
      createInitialOtaWizardState(),
      { type: 'reconcile_inputs' },
      mobileInputs,
    );
    expect(res.shouldRunAutoPreflight).toBe(true);
    expect(res.derived.showStep1).toBe(true);
    expect(res.derived.showStep2).toBe(true);
    expect(res.derived.showStep3).toBe(true);
  });

  it('终态（completed/failed/preview_simulated）断连时驻留 Step 3 展示恢复指引，且禁用刷写与自动预检', () => {
    const step3State = { ...createInitialOtaWizardState(), activeStep: 3 as OtaWizardStep };

    for (const phase of ['completed', 'failed', 'preview_simulated'] as const) {
      for (const isMobileFormFactor of [false, true]) {
        const disconnectedAfterTerminal = makeInputs({
          isMobileFormFactor,
          preflight: null,
          otaProgress: makeIdleOta(phase, 0),
          otaLinkKey: '2|none|Usb|Stock125|0',
        });
        const res = transitionOtaWizard(
          step3State,
          { type: 'reconcile_inputs' },
          disconnectedAfterTerminal,
        );
        expect(res.state.activeStep).toBe(3);
        expect(res.derived.keepStep3VisibleForResult).toBe(true);
        expect(res.derived.showStep3).toBe(true);
        expect(res.derived.canStartFlash).toBe(false);
        expect(res.derived.steps[0].disabled).toBe(false);
        expect(res.derived.steps[1].disabled).toBe(false);
        expect(res.derived.steps[2].disabled).toBe(true);
        expect(res.shouldRunAutoPreflight).toBe(false);
      }
    }

    // 负向门禁回归：idle 阶段断连仍必须回退 Step 2 并禁用 Step 3
    const disconnectedIdle = makeInputs({
      preflight: null,
      otaProgress: makeIdleOta('idle', 0),
      otaLinkKey: '2|none|Usb|Stock125|0',
    });
    const idleRes = transitionOtaWizard(step3State, { type: 'reconcile_inputs' }, disconnectedIdle);
    expect(idleRes.state.activeStep).toBe(2);
    expect(idleRes.derived.keepStep3VisibleForResult).toBe(false);
    expect(idleRes.derived.steps[2].disabled).toBe(true);
    expect(idleRes.derived.canStartFlash).toBe(false);

    // 档位不匹配时即使处于 completed 也不锁定驻留 Step 3
    const mismatchAfterComplete = makeInputs({
      selectedTarget: 'v2-full',
      inspectedPatch: makeInspect('v2-lite'),
      preflight: null,
      otaProgress: makeIdleOta('completed', 0),
    });
    const mismatchRes = transitionOtaWizard(
      step3State,
      { type: 'reconcile_inputs' },
      mismatchAfterComplete,
    );
    expect(mismatchRes.derived.keepStep3VisibleForResult).toBe(false);
    expect(mismatchRes.state.activeStep).toBe(2);

    // 完刷态或存在待复位链路标记时，即使保留了 preflight 与 5/5 清单也绝对禁止二次直刷
    const completedPreserved = makeInputs({
      preflight: makePreflight(true),
      checklist: [true, true, true, true, true],
      otaProgress: makeIdleOta('completed', 0),
      pendingPostOtaLinkReset: false,
    });
    expect(deriveOtaWizard(completedPreserved, 3).canStartFlash).toBe(false);
    expect(deriveOtaWizard(completedPreserved, 3).step2Ready).toBe(true);

    const pendingResetIdle = makeInputs({
      preflight: makePreflight(true),
      checklist: [true, true, true, true, true],
      otaProgress: makeIdleOta('idle', 0),
      pendingPostOtaLinkReset: true,
    });
    expect(deriveOtaWizard(pendingResetIdle, 3).canStartFlash).toBe(false);
  });

  it('静音提示音包（xresSilentPack）与已准备镜像不同步时锁定 Step 2/3、禁止刷机并阻断自动预检', () => {
    const staleSilentInputs = makeInputs({
      selectedTarget: 'v2-full',
      preparedSource: 'auto_cache',
      inspectedPatch: { ...makeInspect('v2-full'), xresSilentPack: false },
      xresSilentPack: true,
      preflight: makePreflight(true),
    });
    const derived = deriveOtaWizard(staleSilentInputs, 1);
    expect(derived.silentPackOutOfSync).toBe(true);
    expect(derived.canEnterStep2).toBe(false);
    expect(derived.canEnterStep3).toBe(false);
    expect(derived.canStartFlash).toBe(false);
    expect(derived.steps[0].done).toBe(false);
    expect(derived.steps[1].disabled).toBe(true);
    expect(derived.steps[2].disabled).toBe(true);

    // 处于 Step 2 时切换静音提示音选项立即退回 Step 1，且移动端不跑自动预检
    const clampedFromStep2 = transitionOtaWizard(
      { ...createInitialOtaWizardState(), activeStep: 2 },
      { type: 'reconcile_inputs' },
      staleSilentInputs,
    );
    expect(clampedFromStep2.state.activeStep).toBe(1);
    expect(clampedFromStep2.shouldRunAutoPreflight).toBe(false);

    const mobileStale = transitionOtaWizard(
      createInitialOtaWizardState(),
      { type: 'reconcile_inputs' },
      { ...staleSilentInputs, isMobileFormFactor: true, preflight: null },
    );
    expect(mobileStale.derived.silentPackOutOfSync).toBe(true);
    expect(mobileStale.shouldRunAutoPreflight).toBe(false);

    // 重新生成静音镜像后恢复同步并放行
    const syncedSilent = deriveOtaWizard(
      {
        ...staleSilentInputs,
        inspectedPatch: { ...makeInspect('v2-full'), xresSilentPack: true },
      },
      1,
    );
    expect(syncedSilent.silentPackOutOfSync).toBe(false);
    expect(syncedSilent.canEnterStep2).toBe(true);
    expect(syncedSilent.canStartFlash).toBe(true);

    // 本地导入（local_import）与原厂回滚（stock-1.2.5）不受静音包不同步影响
    const localImport = deriveOtaWizard(
      { ...staleSilentInputs, preparedSource: 'local_import' },
      1,
    );
    expect(localImport.silentPackOutOfSync).toBe(false);
    expect(localImport.canEnterStep2).toBe(true);

    const stockRollback = deriveOtaWizard(
      {
        ...staleSilentInputs,
        selectedTarget: 'stock-1.2.5',
        inspectedPatch: { ...makeInspect('stock-1.2.5'), xresSilentPack: false },
        xresSilentPack: true,
      },
      1,
    );
    expect(stockRollback.silentPackOutOfSync).toBe(false);
    expect(stockRollback.canEnterStep2).toBe(true);
  });
});
