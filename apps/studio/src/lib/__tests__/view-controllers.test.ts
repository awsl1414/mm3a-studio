import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDisconnectedSnapshot } from '../constants';
import { AiProfileFormController } from '../controllers/ai-profile-form.svelte';
import { AiSettingsController } from '../controllers/ai-settings-controller.svelte';
import { CommunityAuthFormController } from '../controllers/community-auth-form.svelte';
import { DevLabController, formatDevLabBytes } from '../controllers/dev-lab-controller.svelte';
import {
  applyQuickPeqProfileToDevice,
  buildBandTemplate,
  clampWorkbenchPreGainStep,
  createHoldRepeater,
  createMobilePeqActions,
  dispatchWorkbenchKeydown,
  formatMobileFreq,
  freqToLogSliderRatio,
  isQuickPeqProfileActive,
  logSliderRatioToFreq,
  logSliderRatioToQ,
  parseDirectBandEdit,
  qToLogSliderRatio,
  selectHardwareEqPresetAndSync,
  snapGainWithZeroDetent,
  stepFrequencyLogRelative,
  stepGainLinear,
  stepQLinear,
  writeCommunityPresetAndSync,
} from '../controllers/peq-workbench-actions';
import { DevLabEngine } from '../dev/dev-lab-engine.svelte';
import { AiStore, createDefaultAiStatus } from '../stores/ai.svelte';
import { CommunityStore } from '../stores/community.svelte';
import { LogsStore } from '../stores/logs.svelte';
import type { QuickPeqProfile } from '../stores/quick-peq.svelte';
import type {
  AiModelProfileSummaryDto,
  CommunityPresetRemoteDto,
  LinuxUsbPermissionStatusDto,
  PeqBand,
} from '../types';

function makeProfile(overrides: Partial<AiModelProfileSummaryDto> = {}): AiModelProfileSummaryDto {
  return {
    id: 'prof-1',
    name: 'OpenAI Main',
    providerKind: 'openai_responses',
    baseUrl: 'https://api.openai.com/v1',
    model: 'gpt-5-mini',
    availableModels: ['gpt-5-mini', 'gpt-4.1-mini'],
    timeoutMs: 15_000,
    hasApiKey: true,
    apiKeyMask: '****1234',
    lastTestOk: null,
    lastLatencyMs: null,
    ...overrides,
  };
}

function makeCommunityPreset(
  overrides: Partial<CommunityPresetRemoteDto> = {},
): CommunityPresetRemoteDto {
  return {
    id: 'preset-1',
    region: 'cn',
    title: 'Harman Warm',
    author: 'Tester',
    summary: 'Balanced warm tuning',
    tag: 'music',
    tags: ['music'],
    downloads: 120,
    likes: 15,
    favoritesCount: 8,
    commentsCount: 2,
    liked: false,
    favorited: false,
    verified: true,
    isFeatured: false,
    preGainDb: -2.0,
    bands: [
      { index: 0, freq_hz: 100, q: 1.0, gain_db: 2.5, filter_type: 'Peaking' },
      { index: 1, freq_hz: 1000, q: 1.0, gain_db: 0, filter_type: 'Peaking' },
    ],
    ...overrides,
  };
}

describe('AiProfileFormController', () => {
  it('校验必填字段、支持模型发现导入与提交保存', async () => {
    const store = new AiStore();
    store.status = createDefaultAiStatus();

    const fetchSpy = vi.spyOn(store, 'fetchProviderModels').mockResolvedValue({
      providerKind: 'openai_responses',
      baseUrl: 'https://api.openai.com/v1',
      models: [
        { id: 'gpt-5-mini', displayName: 'GPT-5 Mini', ownedBy: 'openai' },
        { id: 'gpt-5', displayName: 'GPT-5', ownedBy: 'openai' },
      ],
    });
    const testSpy = vi.spyOn(store, 'testConnection').mockResolvedValue({
      ok: true,
      latencyMs: 142,
      modelEcho: 'gpt-5',
      message: 'ok',
    });
    const upsertSpy = vi.spyOn(store, 'upsertProfile').mockResolvedValue(store.status);

    const onSaved = vi.fn();
    const onOpenChange = vi.fn();
    const form = new AiProfileFormController({
      getStore: () => store,
      onSaved,
      onOpenChange,
    });

    form.syncFromProps(true, null, null);
    expect(form.providerKind).toBe('openai_responses');
    expect(form.model).toBe('gpt-5-mini');

    // URL 非法时返回确定性错误码，不发起请求
    form.baseUrl = 'ftp://invalid';
    expect(await form.fetchModels()).toBe(false);
    expect(form.validationErrorCode).toBe('url_required');
    expect(fetchSpy).not.toHaveBeenCalled();

    // 修正 URL 后拉取远端模型并按关键字过滤 + 批量导入
    form.baseUrl = 'https://api.openai.com/v1';
    expect(await form.fetchModels()).toBe(true);
    expect(form.discoveryOpen).toBe(true);
    form.discoverySearch = 'gpt-5';
    form.selectAllFiltered();
    form.importSelectedDiscovered();
    expect(form.availableModels).toContain('gpt-5');
    expect(form.discoveryOpen).toBe(false);

    // 连通性测试
    form.selectMountedModel('gpt-5');
    const testRes = await form.testDraft();
    expect(testRes?.ok).toBe(true);
    expect(testSpy).toHaveBeenCalledTimes(1);

    // 名称为空被拦截
    form.name = '   ';
    expect(await form.submit(true)).toBe(false);
    expect(form.validationErrorCode).toBe('name_required');

    // 合法提交后触发回调并关闭弹窗
    form.name = 'My OpenAI';
    expect(await form.submit(true)).toBe(true);
    expect(upsertSpy).toHaveBeenCalledWith(
      expect.objectContaining({
        name: 'My OpenAI',
        model: 'gpt-5',
        setActive: true,
      }),
    );
    expect(onSaved).toHaveBeenCalledTimes(1);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it('编辑已有配置时回填字段并支持移除当前模型回退', () => {
    const store = new AiStore();
    const form = new AiProfileFormController({ getStore: () => store });
    const profile = makeProfile();

    form.syncFromProps(true, profile, null);
    expect(form.profileId).toBe('prof-1');
    expect(form.name).toBe('OpenAI Main');
    expect(form.availableModels).toEqual(['gpt-5-mini', 'gpt-4.1-mini']);

    form.removeMountedModel('gpt-5-mini');
    expect(form.availableModels).toEqual(['gpt-4.1-mini']);
    expect(form.model).toBe('gpt-4.1-mini');
  });
});

describe('AiSettingsController', () => {
  it('编排快捷草稿保存、总开关切换与删除确认流', async () => {
    const store = new AiStore();
    const profile = makeProfile();
    store.status = { ...createDefaultAiStatus(), profiles: [] };
    const onStatusChange = vi.fn();

    const ctrl = new AiSettingsController({
      getStore: () => store,
      onStatusChange,
    });

    // 无配置时开启总开关应打开创建弹窗
    expect(await ctrl.toggleMaster(true)).toBe(false);
    expect(ctrl.editorOpen).toBe(true);
    ctrl.editorOpen = false;

    // 快捷草稿保存成功
    vi.spyOn(store, 'upsertProfile').mockImplementation(async () => {
      store.status = {
        ...store.status,
        enabled: true,
        activeProfileId: profile.id,
        profiles: [profile],
      };
      return store.status;
    });
    ctrl.openQuickDraft(store.status.providerPresets[0]);
    ctrl.quickDraftApiKey = 'sk-test';
    expect(await ctrl.saveQuickDraft()).toBe(true);
    expect(ctrl.quickDraftOpen).toBe(false);
    expect(ctrl.quickDraftApiKey).toBe('');
    expect(ctrl.savedNotice).toBe(true);

    // 删除配置清空 confirmDeleteId
    vi.spyOn(store, 'deleteProfile').mockResolvedValue(true);
    ctrl.confirmDeleteId = profile.id;
    expect(await ctrl.deleteProfile(profile.id)).toBe(true);
    expect(ctrl.confirmDeleteId).toBeNull();
    expect(onStatusChange).toHaveBeenCalled();
  });
});

describe('CommunityAuthFormController', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('登录立即清空本地明文密码并在成功后关闭弹窗刷新社区', async () => {
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    const loginSpy = vi.spyOn(community, 'login').mockResolvedValue(true);
    const refreshSpy = vi.spyOn(community, 'refreshAll').mockResolvedValue();
    const onAuthModalChange = vi.fn();

    const form = new CommunityAuthFormController({
      community,
      initialRegion: 'cn',
      onAuthModalChange,
    });
    form.loginAccount = 'user@example.com';
    form.loginSecret = 'super-secret-123';

    const pending = form.login();
    // 提交瞬间即清空响应式密码字段
    expect(form.loginSecret).toBe('');
    expect(await pending).toBe(true);
    expect(loginSpy).toHaveBeenCalledWith({
      region: 'cn',
      authMode: 'password',
      account: 'user@example.com',
      secret: 'super-secret-123',
    });
    expect(onAuthModalChange).toHaveBeenCalledWith(false);
    expect(refreshSpy).toHaveBeenCalledTimes(1);
    form.destroy();
  });

  it('注册表单校验、邮箱验证码 60s 倒计时及注册成功后切回登录并预填邮箱', async () => {
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    vi.spyOn(community, 'sendEmailCode').mockResolvedValue(true);
    vi.spyOn(community, 'register').mockResolvedValue({
      region: 'cn',
      username: 'audiophile',
      emailHint: 'n***@example.com',
    });

    const form = new CommunityAuthFormController({ community });
    form.loginAccount = 'new@example.com';
    form.openRegisterFromLogin();
    expect(form.authTab).toBe('register');
    expect(form.registerEmail).toBe('new@example.com');

    form.registerUsername = 'audiophile';
    expect(form.isRegisterUsernameValid).toBe(true);
    expect(form.isRegisterEmailValid).toBe(true);

    expect(await form.sendEmailCode()).toBe(true);
    expect(form.emailCodeSentTo).toBe('new@example.com');
    expect(form.emailCodeCooldown).toBeGreaterThan(0);

    // 冷却期间不可重复发送
    expect(await form.sendEmailCode()).toBe(false);
    vi.advanceTimersByTime(65_000);
    expect(form.emailCodeCooldown).toBe(0);

    form.registerCode = '123456';
    form.registerPassword = 'Password123!';
    form.registerConfirmPassword = 'Password123!';
    expect(form.canSubmitRegister).toBe(true);

    expect(await form.register()).toBe(true);
    expect(form.authTab).toBe('login');
    expect(form.loginAccount).toBe('new@example.com');
    expect(form.registerPassword).toBe('');
    expect(form.registerCode).toBe('');
    form.destroy();
  });

  it('关闭认证弹窗时清理错误与全部敏感字段', () => {
    const community = new CommunityStore({ logs: new LogsStore() });
    community.authError = {
      code: 'TRANSPORT_IO',
      message: 'bad credentials',
      recoverable: true,
      details: { reason: 'community_account_not_found' },
    };
    const onAuthModalChange = vi.fn();
    const form = new CommunityAuthFormController({ community, onAuthModalChange });
    form.loginSecret = 'secret';
    form.registerPassword = 'secret';
    expect(form.authErrorReason).toBe('community_account_not_found');

    form.handleModalOpenChange(false);
    expect(community.authError).toBeNull();
    expect(form.loginSecret).toBe('');
    expect(form.registerPassword).toBe('');
    expect(onAuthModalChange).toHaveBeenCalledWith(false);
  });
});

describe('peq-workbench-actions', () => {
  it('覆盖对数滑块映射、零点磁吸、步进与直输解析', () => {
    expect(snapGainWithZeroDetent(0.15)).toBe(0);
    expect(snapGainWithZeroDetent(-0.19)).toBe(0);
    expect(snapGainWithZeroDetent(3.44)).toBe(3.4);
    expect(snapGainWithZeroDetent(99)).toBe(12);

    const fRatio = freqToLogSliderRatio(200);
    expect(fRatio).toBeCloseTo(1 / 3, 2);
    expect(logSliderRatioToFreq(fRatio)).toBe(200);

    const qRatio = qToLogSliderRatio(1.0);
    expect(qRatio).toBeCloseTo(0.5, 4);
    expect(logSliderRatioToQ(qRatio)).toBe(1.0);

    expect(stepGainLinear(1.0, 0.1)).toBe(1.1);
    expect(stepFrequencyLogRelative(1000, 1, 0.02)).toBe(1020);
    expect(stepQLinear(1.0, 0.05)).toBe(1.05);
    expect(formatMobileFreq(1250)).toBe('1.25 kHz');
    expect(formatMobileFreq(80)).toBe('80 Hz');
    expect(clampWorkbenchPreGainStep(-0.2, 0.5)).toBe(0);

    expect(parseDirectBandEdit('gain', '4.26')).toEqual({ gain_db: 4.3 });
    expect(parseDirectBandEdit('freq', '1000')).toEqual({ freq_hz: 1000 });
    expect(parseDirectBandEdit('freq', '999999')).toBeNull();
    expect(parseDirectBandEdit('q', '2.555')).toEqual({ q: 2.56 });
    expect(buildBandTemplate(8)).toHaveLength(8);
    expect(buildBandTemplate(18)).toHaveLength(18);
  });

  it('覆盖社区预设写入同步、硬件预设切换与控制台快捷 PEQ 防削波应用', async () => {
    const preset = makeCommunityPreset();
    const syncWorkbenchFromDevice = vi.fn();
    const applyRemotePreset = vi.fn().mockResolvedValue(true);

    const ok = await writeCommunityPresetAndSync(preset, {
      applyRemotePreset,
      getDevicePeqSnapshot: () => ({ bands: preset.bands, preGainDb: -2.0 }),
      syncWorkbenchFromDevice,
    });
    expect(ok).toBe(true);
    expect(syncWorkbenchFromDevice).toHaveBeenCalledWith(preset.bands, -2.0, true);

    const setEqPreset = vi.fn().mockResolvedValue(undefined);
    expect(
      await selectHardwareEqPresetAndSync('Monitor', {
        canSwitchEqPreset: false,
        setEqPreset,
        getDevicePeqSnapshot: () => ({ bands: [], preGainDb: 0 }),
        syncWorkbenchFromDevice,
      }),
    ).toBe(false);
    expect(setEqPreset).not.toHaveBeenCalled();

    const quickProfile: QuickPeqProfile = {
      id: 'qp-1',
      name: 'Bass Boost',
      sourceKind: 'custom',
      sourceId: null,
      preGainDb: 0,
      bands: [{ index: 0, freq_hz: 80, q: 1.0, gain_db: 6.0, filter_type: 'Peaking' }],
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00Z',
    };
    const applyPeqBands = vi.fn().mockResolvedValue(true);
    const setActiveQuickPeqId = vi.fn();
    const notify = vi.fn();
    const openInWorkbench = vi.fn();

    // 可写时自动叠加负防削波余量
    const applied = await applyQuickPeqProfileToDevice(quickProfile, {
      canWritePeqHardware: true,
      sampleRateHz: 48_000,
      persistMode: 'persistent',
      applyPeqBands,
      setActiveQuickPeqId,
      notify,
      openInWorkbench,
    });
    expect(applied).toBe(true);
    expect(applyPeqBands).toHaveBeenCalledTimes(1);
    const [, appliedPreGain, persisted] = applyPeqBands.mock.calls[0];
    expect(appliedPreGain).toBeLessThan(0);
    expect(persisted).toBe(true);
    expect(setActiveQuickPeqId).toHaveBeenCalledWith('qp-1');

    // 只读时跳转调音台预览，不写硬件
    const previewOnly = await applyQuickPeqProfileToDevice(quickProfile, {
      canWritePeqHardware: false,
      sampleRateHz: 48_000,
      persistMode: 'temporary',
      applyPeqBands,
      setActiveQuickPeqId,
      notify,
      openInWorkbench,
    });
    expect(previewOnly).toBe(false);
    expect(openInWorkbench).toHaveBeenCalledWith(quickProfile);

    expect(
      isQuickPeqProfileActive(quickProfile, {
        isOnline: true,
        eqPreset: 'CustomPeq',
        activeProfileId: 'qp-1',
        hardwareBands: [],
        hardwarePreGainDb: 0,
      }),
    ).toBe(true);
  });

  it('覆盖快捷键分发、长按连发器与移动端调音台动作桥', async () => {
    const undo = vi.fn();
    const redo = vi.fn();
    const toggleGlobalBypass = vi.fn();
    const toggleDeviceVsDraftCompare = vi.fn();

    const evUndo = {
      key: 'z',
      ctrlKey: true,
      metaKey: false,
      shiftKey: false,
      altKey: false,
      preventDefault: vi.fn(),
    } as unknown as KeyboardEvent;
    expect(
      dispatchWorkbenchKeydown(evUndo, {
        globalBypass: false,
        deviceCompareMode: false,
        toggleGlobalBypass,
        toggleDeviceVsDraftCompare,
        undo,
        redo,
      }),
    ).toBe(true);
    expect(undo).toHaveBeenCalledTimes(1);

    const evEsc = {
      key: 'Escape',
      preventDefault: vi.fn(),
    } as unknown as KeyboardEvent;
    expect(
      dispatchWorkbenchKeydown(evEsc, {
        globalBypass: true,
        deviceCompareMode: false,
        toggleGlobalBypass,
        toggleDeviceVsDraftCompare,
        undo,
        redo,
      }),
    ).toBe(true);
    expect(toggleGlobalBypass).toHaveBeenCalledTimes(1);

    // HoldRepeater 仅单击触发 1 次
    const hold = createHoldRepeater(300, 50);
    const stepFn = vi.fn();
    hold.handleClick(stepFn, false);
    expect(stepFn).toHaveBeenCalledTimes(1);
    hold.stop();

    // MobilePeqActions 在达到段数上限时不新增频段
    const addBand = vi.fn();
    let writing = false;
    const writeToDevice = vi.fn().mockResolvedValue(true);
    const actions = createMobilePeqActions(
      {
        selectBand: vi.fn(),
        updateBand: vi.fn(),
        toggleBandEnabled: vi.fn(),
        resetBand: vi.fn(),
        removeBand: vi.fn(),
        addBand,
        loadExternalPreset: vi.fn(),
        setPreGain: vi.fn(),
        getStashCount: () => 0,
        toggleAbCompare: vi.fn(),
        toggleDeviceVsDraftCompare: vi.fn(),
        writeToDevice,
        loadCuratedPreset: vi.fn(),
        saveCurrentToStash: vi.fn(),
        syncFromDevice: vi.fn(),
        getCanSwitchEqPreset: () => true,
        setEqPreset: vi.fn().mockResolvedValue(undefined),
        getDevicePeqSnapshot: () => ({ bands: [] as PeqBand[], preGainDb: 0 }),
        applyRemoteCommunityPreset: vi.fn().mockResolvedValue(true),
      },
      {
        getCanAddMoreBands: () => false,
        getCanEdit: () => true,
        getWritePersist: () => true,
        getTemplateLabel: (c) => `${c}段`,
        getDefaultStashName: (n) => `Stash #${n}`,
        closeTemplateSheet: vi.fn(),
        closeToolsSheet: vi.fn(),
        switchToWorkbenchMode: vi.fn(),
        setWriting: (v) => {
          writing = v;
        },
        getWriting: () => writing,
      },
    );
    actions.addBand();
    expect(addBand).not.toHaveBeenCalled();
    await actions.writeToDevice();
    expect(writeToDevice).toHaveBeenCalledWith(true);
    expect(writing).toBe(false);
  });
});

describe('DevLabController', () => {
  it('仅在视觉页打开时驱动 FPS 采样循环并在切页/关闭后自动清理', () => {
    const engine = new DevLabEngine();
    const snap = createDisconnectedSnapshot();
    let nextId = 1;
    const pendingFrames = new Map<number, FrameRequestCallback>();
    const cancelledIds: number[] = [];
    let currentNow = 0;

    const ctrl = new DevLabController({
      getEngine: () => engine,
      getPlatformSnapshot: () => snap.platform,
      setLinuxUsbPermission: vi.fn(),
      setAppearanceMode: vi.fn(),
      clearToasts: vi.fn(),
      scheduleFrame: (cb) => {
        const id = nextId++;
        pendingFrames.set(id, cb);
        return id;
      },
      cancelFrame: (id) => {
        cancelledIds.push(id);
        pendingFrames.delete(id);
      },
      nowMs: () => currentNow,
    });

    // 非视觉页不启动 rAF
    ctrl.syncFpsMonitor(true);
    expect(pendingFrames.size).toBe(0);
    expect(ctrl.liveFps).toBe(0);

    // 切至视觉页后采样 30 帧 / 500 ms -> 60 FPS
    ctrl.activeTab = 'visual';
    ctrl.syncFpsMonitor(true);
    expect(pendingFrames.size).toBe(1);

    for (let i = 1; i <= 30; i += 1) {
      const [id, cb] = [...pendingFrames.entries()][0];
      pendingFrames.delete(id);
      currentNow = (i * 500) / 30;
      cb(currentNow);
    }
    expect(ctrl.liveFps).toBe(60);

    // 关闭后取消 rAF 并清零
    ctrl.syncFpsMonitor(false);
    expect(cancelledIds.length).toBeGreaterThan(0);
    expect(ctrl.liveFps).toBe(0);
  });

  it('编排轨道预设、Linux udev 注入、虚拟时钟、不变量体检与字节格式化', () => {
    const engine = new DevLabEngine();
    const snap = createDisconnectedSnapshot();
    const setLinuxUsbPermission = vi.fn<(status: LinuxUsbPermissionStatusDto) => void>();
    const clearToasts = vi.fn();

    const ctrl = new DevLabController({
      getEngine: () => engine,
      getPlatformSnapshot: () => snap.platform,
      setLinuxUsbPermission,
      setAppearanceMode: vi.fn(),
      clearToasts,
    });

    ctrl.applyTrackPreset('linux-udev');
    expect(setLinuxUsbPermission).toHaveBeenCalledWith(
      expect.objectContaining({ state: 'permission_denied' }),
    );
    expect(ctrl.statusLine).toContain('Linux hidraw');

    ctrl.applyTrackPreset('v2-full-18');
    expect(ctrl.statusLine).toBe('轨道已切换：v2-full-18');

    ctrl.dateInput = '2026-12-25';
    ctrl.hourInput = 21;
    ctrl.minuteInput = 30;
    ctrl.applyCustomClock();
    expect(ctrl.statusLine).toContain('2026-12-25 21:30');

    ctrl.clearToasts();
    expect(clearToasts).toHaveBeenCalledTimes(1);

    ctrl.runInvariants();
    expect(ctrl.statusLine).toContain('不变量体检完成');

    expect(formatDevLabBytes(0)).toBe('0 B');
    expect(formatDevLabBytes(512)).toBe('512 B');
    expect(formatDevLabBytes(2048)).toBe('2.0 KB');
    expect(formatDevLabBytes(2 * 1024 * 1024)).toBe('2.00 MB');
  });
});
