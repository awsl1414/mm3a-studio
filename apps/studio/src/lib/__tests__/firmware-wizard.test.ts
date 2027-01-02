import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import FirmwareView from '../../components/FirmwareView.svelte';
import { createDisconnectedSnapshot, FOT_CONSTANTS } from '../constants';
import { MockStudioTransport } from '../mock-transport';
import { PLATFORM_CAPABILITY_MATRIX } from '../platform-registry';
import { deviceStore, i18nStore, otaStore } from '../stores';
import type { CommandError, InputSource, OtaPreflightDto } from '../types';

function makeValidFotBuffer(): ArrayBuffer {
  const buf = new ArrayBuffer(FOT_CONSTANTS.EXPECTED_SIZE);
  const bytes = new Uint8Array(buf);
  FOT_CONSTANTS.MAGIC_BYTES.forEach((b, idx) => {
    bytes[idx] = b;
  });
  new DataView(buf).setUint32(
    FOT_CONSTANTS.ROM_PRODUCT_ID_OFFSET,
    FOT_CONSTANTS.ROM_PRODUCT_ID,
    true,
  );
  return buf;
}

function makeBlockedPreflight(
  reason: string = 'usb_still_connected',
  overrides: Partial<OtaPreflightDto> = {},
): OtaPreflightDto {
  return {
    ready: false,
    fotPath: '/mock/firmware/patched/MM3A-v2-full.fot',
    usbDisconnected: reason !== 'usb_still_connected',
    bleConnected: reason !== 'ble_not_connected',
    gaiaCoreVerified: reason !== 'ble_not_connected',
    batteryOrAcStable: reason !== 'ble_not_connected',
    fotVerified: true,
    blockingReason: reason,
    checks: [
      { id: 'fot_gate', passed: true, detail: 'ok' },
      {
        id: 'ble_link',
        passed: reason !== 'ble_not_connected' && reason !== 'not_in_bluetooth_mode',
        detail: 'ble check',
      },
      { id: 'usb_unplugged', passed: reason !== 'usb_still_connected', detail: 'usb check' },
      { id: 'gaia_core', passed: reason !== 'ble_not_connected', detail: 'gaia check' },
      { id: 'ac_power', passed: reason !== 'ble_not_connected', detail: 'ac check' },
    ],
    warnings: [],
    ...overrides,
  };
}

function makeReadyPreflight(): OtaPreflightDto {
  return {
    ready: true,
    fotPath: '/mock/firmware/patched/MM3A-v2-full.fot',
    usbDisconnected: true,
    bleConnected: true,
    gaiaCoreVerified: true,
    batteryOrAcStable: true,
    fotVerified: true,
    blockingReason: null,
    checks: [
      { id: 'fot_gate', passed: true, detail: 'ok' },
      { id: 'ble_link', passed: true, detail: 'ok' },
      { id: 'usb_unplugged', passed: true, detail: 'ok' },
      { id: 'gaia_core', passed: true, detail: 'ok' },
      { id: 'ac_power', passed: true, detail: 'ok' },
    ],
    warnings: [],
  };
}

async function flushAsyncTicks(rounds = 4): Promise<void> {
  for (let i = 0; i < rounds; i += 1) {
    await Promise.resolve();
  }
  flushSync();
}

describe('FirmwareView 3 步向导门控与自动连接预检', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;
  let transport: MockStudioTransport;
  const prevSnapshot = deviceStore.snapshot;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
    transport = new MockStudioTransport('Stock125');
    otaStore.destroy();
    otaStore.attachTransport(transport);
    otaStore.selectTarget('v2-full');
    otaStore.clearFot();
    otaStore.resetChecklist();
    otaStore.syncOtaStatus({
      phase: 'idle',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: true,
      firmwareTrack: 'Stock125',
      firmwareVersion: '1.2.5',
      transportMode: 'ble_gatt',
      inputSource: 'Bluetooth',
      platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    };
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    otaStore.destroy();
    otaStore.clearFot();
    otaStore.resetChecklist();
    otaStore.syncOtaStatus({
      phase: 'idle',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    deviceStore.snapshot = prevSnapshot;
    host.remove();
  });

  function getStepPill(step: 1 | 2 | 3): HTMLButtonElement | null {
    return host.querySelector<HTMLButtonElement>(
      `[data-testid="firmware-wizard-stepper"] button[data-wizard-step="${step}"]`,
    );
  }

  it('未准备固件或目标轨道错配时禁用 Step 2/3 胶囊并保持单主 CTA；对齐目标后放行 Step 2', async () => {
    instance = mount(FirmwareView, { target: host });
    flushSync();

    // 1. 初始未就绪（默认 auto 模式）：Step 1 可点，Step 2/3 胶囊禁用，底部为唯一主 CTA（准备并进入预检）
    expect(getStepPill(1)?.disabled).toBe(false);
    expect(getStepPill(2)?.disabled).toBe(true);
    expect(getStepPill(3)?.disabled).toBe(true);
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);
    expect(host.querySelector('[data-testid="firmware-auto-prepare-btn"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-next-step2-btn"]')).toBeNull();

    // 切至导入模式时，底部展示禁用的「下一步：连接预检」，且仍严格仅 1 个主 CTA（选择 .fot 文件）
    host
      .querySelector<HTMLButtonElement>(
        '[data-testid="firmware-source-mode"] button[data-segment-id="import"]',
      )
      ?.click();
    flushSync();
    const nextStep2Btn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-next-step2-btn"]',
    );
    expect(nextStep2Btn?.disabled).toBe(true);
    expect(nextStep2Btn?.classList.contains('studio-disabled-surface')).toBe(true);
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);

    host
      .querySelector<HTMLButtonElement>(
        '[data-testid="firmware-source-mode"] button[data-segment-id="auto"]',
      )
      ?.click();
    flushSync();

    // 强点 Step 2 / Step 3 胶囊仍停留在 Step 1
    getStepPill(2)?.click();
    getStepPill(3)?.click();
    flushSync();
    expect(host.querySelector('[data-testid="firmware-step-1"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-step-2"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-step-3"]')).toBeNull();

    // 2. 准备 v2-lite 固件但当前选中目标为 v2-full（profileMismatch=true）：仍禁进 Step 2/3，且仅 1 个主 CTA
    otaStore.selectTarget('v2-lite');
    await otaStore.prepareOfficialFirmware();
    otaStore.selectTarget('v2-full');
    flushSync();
    expect(otaStore.fotValidated).toBe(true);
    expect(getStepPill(2)?.disabled).toBe(true);
    expect(getStepPill(3)?.disabled).toBe(true);
    expect(host.querySelector('[data-testid="firmware-next-step2-btn"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-profile-mismatch-banner"]')).not.toBeNull();
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);

    // 3. 对齐目标轨道后放行 Step 2，底部切为「下一步：连接预检」单一主 CTA，未预检前仍禁进 Step 3
    otaStore.selectTarget('v2-lite');
    flushSync();
    expect(getStepPill(2)?.disabled).toBe(false);
    expect(getStepPill(3)?.disabled).toBe(true);
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="firmware-next-step2-btn"]')?.disabled,
    ).toBe(false);
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);
  });

  it('一键准备直达 Step 2 自动预检；回改 Step 1 切换静音提示音包自动失效就绪态并阻止携带陈旧镜像', async () => {
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValue(makeReadyPreflight());

    instance = mount(FirmwareView, { target: host });
    flushSync();

    // 1. 点击底部唯一主 CTA「准备 v2-full 并进入预检」-> 1-click 直接进入 Step 2 并自动跑 1 次预检
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);
    host.querySelector<HTMLButtonElement>('[data-testid="firmware-auto-prepare-btn"]')?.click();
    await flushAsyncTicks(8);

    expect(host.querySelector('[data-testid="firmware-step-2"]')).not.toBeNull();
    expect(getStepPill(2)?.dataset.active).toBe('1');
    expect(preflightSpy).toHaveBeenCalledTimes(1);

    // 2. 通过折叠 Step 1 条回改 -> 显示绿卡 + 次级「重新生成」+ 唯一主 CTA「下一步：连接预检」
    host.querySelector<HTMLButtonElement>('[data-testid="firmware-collapsed-step-1"]')?.click();
    flushSync();
    expect(host.querySelector('[data-testid="firmware-auto-ready-card"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-auto-rebuild-btn"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-next-step2-btn"]')).not.toBeNull();
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);

    // 3. 展开高级合成选项并勾选静音提示音包 -> 立即隐藏假绿卡、展示琥珀提示、锁定 Step 2 并将底部主 CTA 切为「重新生成」
    host.querySelector<HTMLButtonElement>('[data-testid="firmware-auto-advanced-toggle"]')?.click();
    flushSync();
    const silentCheckbox = host.querySelector<HTMLInputElement>(
      '[data-testid="firmware-auto-advanced-panel"] input[type="checkbox"]',
    );
    expect(silentCheckbox).not.toBeNull();
    silentCheckbox?.click();
    flushSync();

    expect(otaStore.xresSilentPack).toBe(true);
    expect(host.querySelector('[data-testid="firmware-auto-ready-card"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-silent-pack-stale-hint"]')).not.toBeNull();
    expect(getStepPill(2)?.disabled).toBe(true);
    expect(host.querySelector('[data-testid="firmware-next-step2-btn"]')).toBeNull();
    const regenBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-auto-prepare-btn"]',
    );
    expect(regenBtn?.textContent).toContain('重新生成 v2-full 并进入预检');
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);

    // 4. 点击重新生成 -> 产出静音包镜像并一键直达 Step 2
    regenBtn?.click();
    await flushAsyncTicks(8);
    expect(otaStore.inspectedPatch?.xresSilentPack).toBe(true);
    expect(host.querySelector('[data-testid="firmware-step-2"]')).not.toBeNull();
    expect(getStepPill(2)?.dataset.active).toBe('1');
  });

  it('离线构建模式点击「离线合成并进入预检」一键直达 Step 2；回改后降级为次级「重新合成」', async () => {
    vi.spyOn(transport, 'runOtaPreflight').mockResolvedValue(makeReadyPreflight());
    otaStore.baselineFotPath = '/mock/firmware/official/MM3A-1.2.5.fot';

    instance = mount(FirmwareView, { target: host });
    flushSync();

    host
      .querySelector<HTMLButtonElement>(
        '[data-testid="firmware-source-mode"] button[data-segment-id="build"]',
      )
      ?.click();
    flushSync();

    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);
    const buildBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-offline-build-btn"]',
    );
    expect(buildBtn?.textContent).toContain('离线合成 v2-full 并进入预检');
    buildBtn?.click();
    await flushAsyncTicks(8);

    expect(host.querySelector('[data-testid="firmware-step-2"]')).not.toBeNull();

    // 回到 Step 1：离线合成降级为次级「重新合成」，底部「下一步：连接预检」成为唯一主 CTA
    host.querySelector<HTMLButtonElement>('[data-testid="firmware-collapsed-step-1"]')?.click();
    flushSync();
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="firmware-offline-build-btn"]')
        ?.textContent,
    ).toContain('重新合成');
    expect(
      host
        .querySelector<HTMLButtonElement>('[data-testid="firmware-offline-build-btn"]')
        ?.classList.contains('studio-btn-primary'),
    ).toBe(false);
    expect(
      host
        .querySelector<HTMLButtonElement>('[data-testid="firmware-next-step2-btn"]')
        ?.classList.contains('studio-btn-primary'),
    ).toBe(true);
    expect(
      host.querySelectorAll('[data-testid="firmware-step-1"] .studio-btn-primary'),
    ).toHaveLength(1);
  });

  it('进入 Step 2 自动触发 1 次预检；阻塞时升级为「重新预检」且禁进 Step 3，通过后放行 Step 3', async () => {
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValueOnce(makeBlockedPreflight())
      .mockResolvedValueOnce(makeReadyPreflight());

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    flushSync();

    // 停留在 Step 1 时绝不提前触发预检
    expect(preflightSpy).toHaveBeenCalledTimes(0);

    // 点击底部「下一步：连接预检」进入 Step 2 -> 自动触发 1 次预检
    host.querySelector<HTMLButtonElement>('[data-testid="firmware-next-step2-btn"]')?.click();
    await flushAsyncTicks();

    expect(preflightSpy).toHaveBeenCalledTimes(1);
    expect(host.querySelector('[data-testid="firmware-step-2"]')).not.toBeNull();
    const runBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-run-preflight-btn"]',
    );
    const nextStep3Btn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-next-step3-btn"]',
    );
    expect(runBtn?.textContent?.trim()).toBe('重新预检');
    expect(runBtn?.classList.contains('studio-btn-primary')).toBe(true);
    expect(nextStep3Btn?.disabled).toBe(true);
    expect(nextStep3Btn?.classList.contains('studio-disabled-surface')).toBe(true);
    expect(
      host.querySelectorAll('[data-testid="firmware-step-2"] .studio-btn-primary'),
    ).toHaveLength(1);
    expect(getStepPill(3)?.disabled).toBe(true);

    // 切回 Step 1 再回到 Step 2：已有预检结果，绝不自动重跑
    getStepPill(1)?.click();
    flushSync();
    getStepPill(2)?.click();
    await flushAsyncTicks();
    expect(preflightSpy).toHaveBeenCalledTimes(1);

    // 手动点击「重新预检」并通过后，放行 Step 3，主 CTA 切换至底部「下一步：安全确认」
    host.querySelector<HTMLButtonElement>('[data-testid="firmware-run-preflight-btn"]')?.click();
    await flushAsyncTicks();

    expect(preflightSpy).toHaveBeenCalledTimes(2);
    expect(
      host
        .querySelector<HTMLButtonElement>('[data-testid="firmware-run-preflight-btn"]')
        ?.classList.contains('studio-btn-primary'),
    ).toBe(false);
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="firmware-next-step3-btn"]')?.disabled,
    ).toBe(false);
    expect(
      host
        .querySelector<HTMLButtonElement>('[data-testid="firmware-next-step3-btn"]')
        ?.classList.contains('studio-btn-primary'),
    ).toBe(true);
    expect(
      host.querySelectorAll('[data-testid="firmware-step-2"] .studio-btn-primary'),
    ).toHaveLength(1);
    expect(getStepPill(3)?.disabled).toBe(false);

    // 切换英文验证「Re-run Precheck」按钮文案
    i18nStore.setLocale('en-US');
    flushSync();
    expect(
      host
        .querySelector<HTMLButtonElement>('[data-testid="firmware-run-preflight-btn"]')
        ?.textContent?.trim(),
    ).toBe('Re-run Precheck');

    // 点击进入 Step 3
    host.querySelector<HTMLButtonElement>('[data-testid="firmware-next-step3-btn"]')?.click();
    flushSync();
    expect(host.querySelector('[data-testid="firmware-step-3"]')).not.toBeNull();
    expect(getStepPill(3)?.dataset.active).toBe('1');
  });

  it('预检异常失败（lastError）时绝不循环自动重跑，展示错误横幅并禁进 Step 3', async () => {
    const preflightErr: CommandError = {
      code: 'DAEMON_UNAVAILABLE',
      message: 'daemon offline',
      recoverable: true,
      details: { reason: 'daemon_unavailable' },
    };
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockRejectedValueOnce(preflightErr)
      .mockResolvedValueOnce(makeReadyPreflight());

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    flushSync();

    getStepPill(2)?.click();
    await flushAsyncTicks(8);

    expect(preflightSpy).toHaveBeenCalledTimes(1);
    expect(host.querySelector('[data-testid="firmware-preflight-error-banner"]')).not.toBeNull();
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="firmware-next-step3-btn"]')?.disabled,
    ).toBe(true);
    expect(getStepPill(3)?.disabled).toBe(true);

    // 失败后按钮仍为首次「运行预检」，手动点击重试成功后清除错误并放行 Step 3
    const runBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-run-preflight-btn"]',
    );
    expect(runBtn?.textContent?.trim()).toBe('运行预检');
    runBtn?.click();
    await flushAsyncTicks();

    expect(preflightSpy).toHaveBeenCalledTimes(2);
    expect(host.querySelector('[data-testid="firmware-preflight-error-banner"]')).toBeNull();
    expect(getStepPill(3)?.disabled).toBe(false);
  });

  it('状态失效自动安全回退（Step 3->2 / Step 2->1），且 isOtaLocked 时恒锁定 Step 3', async () => {
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValue(makeReadyPreflight());

    instance = mount(FirmwareView, { target: host });
    otaStore.inspectFotBytes('MM3A-1.2.5-v2-full.fot', makeValidFotBuffer());
    flushSync();

    getStepPill(2)?.click();
    await flushAsyncTicks();
    expect(preflightSpy).toHaveBeenCalledTimes(1);
    getStepPill(3)?.click();
    flushSync();
    expect(getStepPill(3)?.dataset.active).toBe('1');

    // 非锁定状态下预检失效 -> 自动回退至 Step 2（且同一镜像不会无休止重跑）
    otaStore.preflight = null;
    await flushAsyncTicks();
    expect(getStepPill(2)?.dataset.active).toBe('1');
    expect(host.querySelector('[data-testid="firmware-step-2"]')).not.toBeNull();
    expect(preflightSpy).toHaveBeenCalledTimes(1);

    // 非锁定状态下清除固件 -> 自动回退至 Step 1
    otaStore.clearFot();
    flushSync();
    expect(getStepPill(1)?.dataset.active).toBe('1');
    expect(host.querySelector('[data-testid="firmware-step-1"]')).not.toBeNull();

    // OTA 进入 handshaking 锁定态 -> 即使无预检、无固件也恒强制锁定在 Step 3 且全胶囊禁用
    otaStore.syncOtaStatus({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    flushSync();
    expect(getStepPill(3)?.dataset.active).toBe('1');
    expect(host.querySelector('[data-testid="firmware-step-3"]')).not.toBeNull();
    expect(getStepPill(1)?.disabled).toBe(true);
    expect(getStepPill(2)?.disabled).toBe(true);
    expect(getStepPill(3)?.disabled).toBe(true);

    getStepPill(1)?.click();
    flushSync();
    expect(getStepPill(3)?.dataset.active).toBe('1');
  });

  it('移动端固件就绪后自动触发并同屏展示预检结果与阻塞项卡片', async () => {
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
    };
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValueOnce(makeBlockedPreflight());

    instance = mount(FirmwareView, { target: host });
    flushSync();

    // 移动端尚未准备固件时保持 Step 1 + Step 3 同屏精简布局
    expect(host.querySelector('[data-testid="firmware-step-1"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-step-2"]')).toBeNull();
    expect(host.querySelector('[data-testid="firmware-step-3"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="firmware-next-step2-btn"]')).toBeNull();

    // 固件准备就绪后，自动运行一次预检并在同屏展示详细预检卡片与「重新预检」按钮
    await otaStore.prepareOfficialFirmware();
    await flushAsyncTicks();

    expect(preflightSpy).toHaveBeenCalledTimes(1);
    const step2Card = host.querySelector('[data-testid="firmware-step-2"]');
    expect(step2Card).not.toBeNull();
    expect(step2Card?.textContent).toContain('检测到 USB-C 仍连接，请先拔除');
    expect(
      host
        .querySelector<HTMLButtonElement>('[data-testid="firmware-run-preflight-btn"]')
        ?.textContent?.trim(),
    ).toBe('重新预检');
    expect(host.querySelector('[data-testid="firmware-next-step3-btn"]')).toBeNull();
  });

  it('W111 场景 1-4：蓝牙预检通过后切 Usb/Aux/Optical/Coax、插 USB-C（usb/dual）或断连均立即失效重检并拦截', async () => {
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValueOnce(makeReadyPreflight())
      .mockResolvedValue(makeBlockedPreflight('not_in_bluetooth_mode'));

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    flushSync();

    getStepPill(2)?.click();
    await flushAsyncTicks();
    expect(preflightSpy).toHaveBeenCalledTimes(1);
    expect(otaStore.preflight?.ready).toBe(true);
    expect(getStepPill(3)?.disabled).toBe(false);

    const transitions: Array<{
      patch: Partial<typeof deviceStore.snapshot>;
      reason: string;
    }> = [
      { patch: { inputSource: 'Usb' as InputSource }, reason: 'not_in_bluetooth_mode' },
      { patch: { inputSource: 'Aux' as InputSource }, reason: 'not_in_bluetooth_mode' },
      { patch: { inputSource: 'Optical' as InputSource }, reason: 'not_in_bluetooth_mode' },
      { patch: { inputSource: 'Coax' as InputSource }, reason: 'not_in_bluetooth_mode' },
      {
        patch: { inputSource: 'Bluetooth' as InputSource, transportMode: 'usb_hid' },
        reason: 'usb_still_connected',
      },
      {
        patch: { inputSource: 'Bluetooth' as InputSource, transportMode: 'usb+ble' },
        reason: 'usb_still_connected',
      },
      {
        patch: {
          connected: false,
          inputSource: 'Bluetooth' as InputSource,
          transportMode: 'disconnected',
        },
        reason: 'ble_not_connected',
      },
    ];

    let expectedCalls = 1;
    for (const { patch, reason } of transitions) {
      preflightSpy.mockResolvedValueOnce(makeBlockedPreflight(reason));
      deviceStore.snapshot = { ...deviceStore.snapshot, ...patch };
      await flushAsyncTicks(6);
      expectedCalls += 1;
      expect(preflightSpy).toHaveBeenCalledTimes(expectedCalls);
      expect(otaStore.preflight?.ready).toBe(false);
      expect(otaStore.preflight?.blockingReason).toBe(reason);
      expect(getStepPill(3)?.disabled).toBe(true);
      expect(
        host.querySelector<HTMLButtonElement>('[data-testid="firmware-next-step3-btn"]')?.disabled,
      ).toBe(true);
    }
  });

  it('W111 场景 5-6：Step 3 已勾选 01/02 后切 USB/断连自动重置勾选并回退 Step 2；切回纯蓝牙自动重检转绿放行', async () => {
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValueOnce(makeReadyPreflight())
      .mockResolvedValueOnce(makeBlockedPreflight('usb_still_connected'))
      .mockResolvedValueOnce(makeReadyPreflight())
      .mockResolvedValueOnce(makeBlockedPreflight('ble_not_connected'))
      .mockResolvedValueOnce(makeReadyPreflight());

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    flushSync();

    // 进入 Step 2 -> 预检通过 -> 进入 Step 3 并勾完 5 项
    getStepPill(2)?.click();
    await flushAsyncTicks();
    getStepPill(3)?.click();
    flushSync();
    for (let i = 0; i < 5; i += 1) otaStore.toggleStep(i);
    flushSync();
    expect(getStepPill(3)?.dataset.active).toBe('1');
    expect(otaStore.allChecked).toBe(true);

    // 切到 USB：立即失效、重置 01/02、回退 Step 2 并自动重检展示 USB 阻塞
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'usb+ble',
      inputSource: 'Usb',
    };
    await flushAsyncTicks(8);
    expect(getStepPill(2)?.dataset.active).toBe('1');
    expect(otaStore.checklist).toEqual([false, false, true, true, true]);
    expect(otaStore.preflight?.ready).toBe(false);
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="firmware-next-step3-btn"]')?.disabled,
    ).toBe(true);

    // 反向恢复：拔线切回纯蓝牙 -> 自动重检转绿并放行 Step 3
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'ble_gatt',
      inputSource: 'Bluetooth',
    };
    await flushAsyncTicks(8);
    expect(preflightSpy).toHaveBeenCalledTimes(3);
    expect(otaStore.preflight?.ready).toBe(true);
    expect(getStepPill(3)?.disabled).toBe(false);
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="firmware-next-step3-btn"]')?.disabled,
    ).toBe(false);

    // 再进入 Step 3 勾选 01/02 后断连 -> 同样自动回退 Step 2 并重置 01/02
    getStepPill(3)?.click();
    flushSync();
    otaStore.toggleStep(0);
    otaStore.toggleStep(1);
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      connected: false,
      transportMode: 'disconnected',
    };
    await flushAsyncTicks(8);
    expect(getStepPill(2)?.dataset.active).toBe('1');
    expect(otaStore.checklist[0]).toBe(false);
    expect(otaStore.checklist[1]).toBe(false);
    expect(otaStore.preflight?.blockingReason).toBe('ble_not_connected');

    // 重新连接纯蓝牙 -> 再次自动转绿
    deviceStore.snapshot = { ...deviceStore.snapshot, connected: true, transportMode: 'ble_gatt' };
    await flushAsyncTicks(8);
    expect(preflightSpy).toHaveBeenCalledTimes(5);
    expect(otaStore.preflight?.ready).toBe(true);
  });

  it('W111 场景 7-9：慢蓝牙预检竞态被丢弃、同连接态报错不循环重试、firmwareTrack 变化触发失效重检', async () => {
    let resolveSlowBt!: (v: OtaPreflightDto) => void;
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockReturnValueOnce(
        new Promise<OtaPreflightDto>((r) => {
          resolveSlowBt = r;
        }),
      )
      .mockResolvedValueOnce(makeBlockedPreflight('usb_still_connected'))
      .mockRejectedValueOnce({
        code: 'DAEMON_UNAVAILABLE',
        message: 'daemon down',
        recoverable: true,
        details: { reason: 'daemon_unavailable' },
      } satisfies CommandError)
      .mockResolvedValueOnce(makeReadyPreflight());

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    flushSync();

    // 7. Step 2 启动慢蓝牙预检，尚未返回时切 USB -> 迟到蓝牙 ready:true 被彻底丢弃
    getStepPill(2)?.click();
    await flushAsyncTicks(4);
    expect(preflightSpy).toHaveBeenCalledTimes(1);

    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'usb+ble',
      inputSource: 'Usb',
    };
    await flushAsyncTicks(8);
    expect(preflightSpy).toHaveBeenCalledTimes(2);
    expect(otaStore.preflight?.ready).toBe(false);

    resolveSlowBt(makeReadyPreflight());
    await flushAsyncTicks(6);
    expect(otaStore.preflight?.ready).toBe(false);
    expect(otaStore.preflight?.blockingReason).toBe('usb_still_connected');

    // 8. 切换新连接态后预检抛出 RPC 错误 -> 绝不无限重试
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'ble_gatt',
      inputSource: 'Aux',
    };
    await flushAsyncTicks(10);
    expect(preflightSpy).toHaveBeenCalledTimes(3);
    expect(host.querySelector('[data-testid="firmware-preflight-error-banner"]')).not.toBeNull();

    // 9. firmwareTrack 变化触发失效并自动重检一次
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      firmwareTrack: 'V2Full',
      inputSource: 'Bluetooth',
    };
    await flushAsyncTicks(8);
    expect(preflightSpy).toHaveBeenCalledTimes(4);
    expect(host.querySelector('[data-testid="firmware-preflight-error-banner"]')).toBeNull();
    expect(otaStore.preflight?.ready).toBe(true);
  });

  it('W111 场景 10：OTA 锁定态（handshaking/streaming/post_commit_hold）期间断连/切源绝不清状态或离开 Step 3', async () => {
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValue(makeReadyPreflight());

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    flushSync();

    getStepPill(2)?.click();
    await flushAsyncTicks();
    getStepPill(3)?.click();
    flushSync();
    for (let i = 0; i < 5; i += 1) otaStore.toggleStep(i);
    expect(preflightSpy).toHaveBeenCalledTimes(1);

    for (const phase of ['handshaking', 'streaming', 'post_commit_hold'] as const) {
      otaStore.syncOtaStatus({
        phase,
        blocksSent: phase === 'handshaking' ? 0 : 200,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: phase === 'post_commit_hold' ? 5_000 : 0,
        lastError: null,
      });
      flushSync();
      deviceStore.snapshot = {
        ...deviceStore.snapshot,
        connected: phase === 'streaming',
        transportMode: phase === 'handshaking' ? 'disconnected' : 'usb+ble',
        inputSource: phase === 'post_commit_hold' ? 'Usb' : 'Aux',
      };
      await flushAsyncTicks(6);
      expect(getStepPill(3)?.dataset.active).toBe('1');
      expect(otaStore.preflight?.ready).toBe(true);
      expect(otaStore.allChecked).toBe(true);
      expect(preflightSpy).toHaveBeenCalledTimes(1);
    }
  });

  it('W111 场景 11：移动端同屏蓝牙预检通过后切 USB/断连立即失效重检并锁死升级按钮', async () => {
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
    };
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockResolvedValueOnce(makeReadyPreflight())
      .mockResolvedValueOnce(makeBlockedPreflight('usb_still_connected'))
      .mockResolvedValueOnce(makeBlockedPreflight('ble_not_connected'));

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    await flushAsyncTicks();

    expect(preflightSpy).toHaveBeenCalledTimes(1);
    expect(otaStore.preflight?.ready).toBe(true);

    for (let i = 0; i < 5; i += 1) otaStore.toggleStep(i);
    flushSync();
    const startBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-step-3"] button',
    );
    expect(startBtn?.disabled).toBe(false);

    // 切到 USB -> 预检失效重检、01/02 复位、升级按钮立即锁死
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'usb+ble',
      inputSource: 'Usb',
    };
    await flushAsyncTicks(8);
    expect(preflightSpy).toHaveBeenCalledTimes(2);
    expect(otaStore.preflight?.ready).toBe(false);
    expect(otaStore.checklist[0]).toBe(false);
    expect(otaStore.checklist[1]).toBe(false);
    expect(startBtn?.disabled).toBe(true);
    expect(host.querySelector('[data-testid="firmware-step-2"]')?.textContent).toContain(
      '检测到 USB-C 仍连接，请先拔除',
    );

    // 断连 -> 再次失效重检并保持锁死
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      connected: false,
      transportMode: 'disconnected',
      inputSource: 'Bluetooth',
    };
    await flushAsyncTicks(8);
    expect(preflightSpy).toHaveBeenCalledTimes(3);
    expect(otaStore.preflight?.blockingReason).toBe('ble_not_connected');
    expect(startBtn?.disabled).toBe(true);
  });

  it('W112 连续两轮向导全链路：刷完 v2-full 后切回滚 stock-1.2.5 不残留 1674/1674 进度条且 04. 文案准确', async () => {
    vi.spyOn(transport, 'runOtaPreflight').mockResolvedValue(makeReadyPreflight());
    vi.spyOn(transport, 'startBleFf15Ota').mockResolvedValue({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });

    instance = mount(FirmwareView, { target: host });
    await otaStore.prepareOfficialFirmware();
    flushSync();

    // Round 1：完成预检 -> Step 3 -> 勾 5 项 -> 刷完显示 1674/1674 与完成横幅
    getStepPill(2)?.click();
    await flushAsyncTicks();
    getStepPill(3)?.click();
    flushSync();
    for (let i = 0; i < 5; i += 1) otaStore.toggleStep(i);
    await otaStore.startBleFf15Ota(undefined, 'Stock125');
    otaStore.syncOtaStatus({
      phase: 'streaming',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    otaStore.syncOtaStatus({
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 5_000,
      lastError: null,
    });
    otaStore.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-ota-completed-banner"]')).not.toBeNull();
    expect(host.textContent).toContain('1674 / 1674');

    // Round 2（不重建组件与 store！）：切回 Step 1 并选择 stock-1.2.5 回滚
    getStepPill(1)?.click();
    flushSync();
    otaStore.selectRollbackStock125();
    // 模拟后端延迟回推陈旧 completed (1674/1674)
    otaStore.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    await otaStore.prepareOfficialFirmware();
    flushSync();
    expect(otaStore.preparedSource).toBe('auto_cache');
    expect(otaStore.otaProgress.phase).toBe('idle');

    // 进 Step 2 -> Step 3：绝不出现旧 1674/1674 进度卡片与完成横幅
    getStepPill(2)?.click();
    await flushAsyncTicks();
    getStepPill(3)?.click();
    flushSync();
    expect(host.querySelector('[data-testid="firmware-ota-completed-banner"]')).toBeNull();
    expect(host.textContent).not.toContain('1674 / 1674');

    // 校验 04. 双语文案不含「生成」
    const step4El = host.querySelector('[data-testid="firmware-safety-step-3"]');
    expect(step4El?.textContent).toContain('已加载本地缓存官方 1.2.5 固件并通过完整性校验');
    expect(step4El?.textContent).not.toContain('生成');
    i18nStore.setLocale('en-US');
    flushSync();
    expect(step4El?.textContent).toContain(
      'Loaded cached official 1.2.5 firmware with integrity verified',
    );
    i18nStore.setLocale('zh-CN');
    flushSync();

    // 开始 Round 2：离开 Round 1 完刷态已强制重置 01/02，换固件已重置 04，补勾后进度条正常推进
    expect(otaStore.checklist[0]).toBe(false);
    expect(otaStore.checklist[1]).toBe(false);
    expect(otaStore.checklist[3]).toBe(false);
    otaStore.toggleStep(0);
    otaStore.toggleStep(1);
    otaStore.toggleStep(3);
    const round2Start = await otaStore.startBleFf15Ota(undefined, 'V2Full');
    expect(round2Start?.phase).toBe('handshaking');
    otaStore.syncOtaStatus({
      phase: 'streaming',
      blocksSent: 837,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    flushSync();
    expect(host.textContent).toContain('837 / 1674');
    expect(host.textContent).toContain('50%');

    otaStore.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    flushSync();
    expect(host.querySelector('[data-testid="firmware-ota-completed-banner"]')).not.toBeNull();
    expect(host.textContent).toContain('1674 / 1674');
  });

  it('已缓存 1.2.5 且选中原厂 1.2.5 时仍保留检查官方更新入口，下载 1.2.6 后全链路展示准确版本', async () => {
    vi.spyOn(transport, 'getOfficialFirmwareCacheStatus').mockResolvedValueOnce({
      hasCachedBaseline: true,
      baselineVersion: '1.2.5',
      cachedBaselinePath: '/mock/firmware/official/MM3A-1.2.5.fot',
      cachedBaselineSizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      cachedBaselineSha256: 'abc',
      latestOfficialVersion: '1.2.5',
      latestOfficialDesc: null,
      hasNewerOfficialVersion: false,
    });
    const prepareSpy = vi.spyOn(transport, 'prepareOfficialFirmware').mockResolvedValueOnce({
      inspect: {
        path: '/mock/firmware/official/MM3A-1.2.6.fot',
        fileName: 'MM3A-1.2.6.fot',
        sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        magicValid: true,
        bootTag: FOT_CONSTANTS.BOOT_TAG,
        romProductId: '0xC6A3A868',
        crcValid: true,
        sha256: 'sha-126',
        detectedProfile: 'unknown',
        xresSilentPack: false,
        valid: true,
        rejectionReason: null,
      },
      fromCache: false,
      baselinePath: '/mock/firmware/official/MM3A-1.2.6.fot',
      baselineVersion: '1.2.6',
      latestOfficialVersion: '1.2.6',
      latestOfficialDesc: 'Official 1.2.6',
      hasNewerOfficialVersion: true,
    });
    vi.spyOn(transport, 'runOtaPreflight').mockResolvedValueOnce(makeReadyPreflight());

    instance = mount(FirmwareView, { target: host });
    await flushAsyncTicks();
    otaStore.selectRollbackStock125();
    flushSync();

    const checkBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="firmware-auto-redownload-btn"]',
    );
    expect(checkBtn).not.toBeNull();
    expect(checkBtn?.textContent?.trim()).toBe('检查官方更新');

    // 点击「检查官方更新」应触发 forceRedownload: true 联网重新探测
    checkBtn?.click();
    await flushAsyncTicks();
    expect(prepareSpy).toHaveBeenCalledWith(
      expect.objectContaining({ targetProfile: 'stock-1.2.5', forceRedownload: true }),
    );

    // 进入 Step 2 -> Step 3 验证摘要条、04 安全清单与开始刷机按钮均显示「原厂 1.2.6」而非 unknown/1.2.5
    getStepPill(2)?.click();
    await flushAsyncTicks();
    getStepPill(3)?.click();
    flushSync();

    expect(host.textContent).toContain('原厂 1.2.6');
    expect(host.textContent).not.toContain('已校验 · unknown');
    expect(host.querySelector('[data-testid="firmware-safety-step-3"]')?.textContent).toContain(
      '已从官方源下载官方 1.2.6 固件并通过完整性校验',
    );
    expect(host.textContent).toContain('开始无线升级（原厂 1.2.6）');
  });
});
