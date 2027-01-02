import { describe, expect, it, vi } from 'vitest';
import {
  BT_CODEC_CODES,
  COMMUNITY_PRESETS,
  computeSteppedVolume,
  createDisconnectedSnapshot,
  getAbsoluteVolumeQuickTargets,
  getVolumeScaleTicks,
  getVolumeStepDeltas,
  inferInitialPlatformOs,
  SAMPLE_APO_TEXT,
  SAMPLE_ROOM_FR_CSV,
  V2_FLAG_USB_KEEPALIVE,
  volumeStepToDb,
} from '../constants';
import { createMockSnapshot } from '../defaults';
import { MockStudioTransport } from '../mock-transport';
import { DeviceStore } from '../stores/device.svelte';
import { LogsStore } from '../stores/logs.svelte';
import { ToastStore } from '../stores/toast.svelte';
import type { StudioTransport } from '../transport';
import type { StudioSnapshotDto } from '../types';

function delegateTransport(
  base: MockStudioTransport,
  overrides: Partial<StudioTransport>,
): StudioTransport {
  return {
    isPreview: true,
    subscribeSnapshot: (h) => base.subscribeSnapshot(h),
    subscribePreferences: (h) => base.subscribePreferences(h),
    subscribeNavigate: (h) => base.subscribeNavigate(h),
    subscribeAutomation: (h) => base.subscribeAutomation(h),
    subscribePowerLifecycle: (h) => base.subscribePowerLifecycle(h),
    subscribeOtaExitBlocked: (h) => base.subscribeOtaExitBlocked(h),
    getStudioSnapshot: () => base.getStudioSnapshot(),
    setInputSource: (s) => base.setInputSource(s),
    setMasterVolume: (v, persist) => base.setMasterVolume(v, persist),
    stepMasterVolume: (d, unmuteOnUp) => base.stepMasterVolume(d, unmuteOnUp),
    setMute: (m) => base.setMute(m),
    toggleMute: () => base.toggleMute(),
    getSwitchPolicyTable: (track) => base.getSwitchPolicyTable(track),
    setSwitchWithPersistence: (req) => base.setSwitchWithPersistence(req),
    setLrReverse: (r) => base.setLrReverse(r),
    setAutoSleep: (s) => base.setAutoSleep(s),
    setEqPreset: (p) => base.setEqPreset(p),
    setPeqBand: (b) => base.setPeqBand(b),
    applyPeqBands: (b, p, persist) => base.applyPeqBands(b, p, persist),
    setPreGainDb: (d) => base.setPreGainDb(d),
    setLedState: (l) => base.setLedState(l),
    setLrBalance: (b) => base.setLrBalance(b),
    setMonoDownmix: (e) => base.setMonoDownmix(e),
    setBtGameMode: (e) => base.setBtGameMode(e),
    setPromptToneMuted: (m) => base.setPromptToneMuted(m),
    setBootDefaultInput: (s) => base.setBootDefaultInput(s),
    setLdacEnabled: (e) => base.setLdacEnabled(e),
    setMinimizeToTray: (e) => base.setMinimizeToTray(e),
    setVisualPreferences: (p) => base.setVisualPreferences(p),
    openMainWindow: () => base.openMainWindow(),
    focusMainWindowTab: (tab) => base.focusMainWindowTab(tab),
    hideTrayWindow: () => base.hideTrayWindow(),
    getLinuxUsbPermissionStatus: () => base.getLinuxUsbPermissionStatus(),
    installLinuxUdevRules: () => base.installLinuxUdevRules(),
    solveAutoEq: (req) => base.solveAutoEq(req),
    importApoText: (text) => base.importApoText(text),
    exportApoText: (bands, pg) => base.exportApoText(bands, pg),
    getCommunitySession: () => base.getCommunitySession(),
    loginCommunity: (req) => base.loginCommunity(req),
    communitySendEmailCode: (region, email) => base.communitySendEmailCode(region, email),
    communityRegister: (request) => base.communityRegister(request),
    openCommunityWeb: (region) => base.openCommunityWeb(region),
    logoutCommunity: () => base.logoutCommunity(),
    listCommunityPresets: (q) => base.listCommunityPresets(q),
    toggleCommunityLike: (id) => base.toggleCommunityLike(id),
    toggleCommunityFavorite: (id) => base.toggleCommunityFavorite(id),
    listCommunityFavorites: () => base.listCommunityFavorites(),
    listMyCommunityPresets: () => base.listMyCommunityPresets(),
    deleteCommunityPreset: (id) => base.deleteCommunityPreset(id),
    listCommunityTags: () => base.listCommunityTags(),
    listCommunityComments: (id) => base.listCommunityComments(id),
    postCommunityComment: (id, content) => base.postCommunityComment(id, content),
    fetchCommunityAvatar: (path) => base.fetchCommunityAvatar(path),
    fetchOfficialFrCatalog: () => base.fetchOfficialFrCatalog(),
    fetchReferenceCurvePoints: (path) => base.fetchReferenceCurvePoints(path),
    publishCommunityPreset: (req) => base.publishCommunityPreset(req),
    pickFotFile: (t) => base.pickFotFile(t),
    buildOfflinePatchFot: (req) => base.buildOfflinePatchFot(req),
    inspectFotFile: (p) => base.inspectFotFile(p),
    getOfficialFirmwareCacheStatus: () => base.getOfficialFirmwareCacheStatus(),
    prepareOfficialFirmware: (req) => base.prepareOfficialFirmware(req),
    runOtaPreflight: (p) => base.runOtaPreflight(p),
    startBleFf15Ota: (req) => base.startBleFf15Ota(req),
    btEnterPairing: () => base.btEnterPairing(),
    btClearPdl: () => base.btClearPdl(),
    clearBtPairAndPowerOff: (c) => base.clearBtPairAndPowerOff(c),
    setMultipointLabs: (e, ack, dis) => base.setMultipointLabs(e, ack, dis),
    readAcmI2cRegister: (bus, page, reg) => base.readAcmI2cRegister(bus, page, reg),
    writeAcmI2cRegister: (bus, page, reg, val) => base.writeAcmI2cRegister(bus, page, reg, val),
    readDebugRamSnapshot: () => base.readDebugRamSnapshot(),
    getPowerLifecycleStatus: () => base.getPowerLifecycleStatus(),
    getAutomationState: () => base.getAutomationState(),
    syncAutomationConfig: (h, r) => base.syncAutomationConfig(h, r),
    triggerHotkeyAction: (a) => base.triggerHotkeyAction(a),
    evaluateForegroundApp: (p, o) => base.evaluateForegroundApp(p, o),
    getNotificationPermission: () => base.getNotificationPermission(),
    requestNotificationPermission: () => base.requestNotificationPermission(),
    sendSystemNotification: (req) => base.sendSystemNotification(req),
    ...overrides,
  };
}

describe('DeviceStore 初始化竞态、revision 去重、错误处理与 Flash 保护', () => {
  it('严格先订阅 studio://snapshot-updated 事件，再拉取初始快照，并丢弃旧 revision', async () => {
    const callOrder: string[] = [];
    let pushEvent: ((snap: StudioSnapshotDto) => void) | null = null;
    const base = new MockStudioTransport('V2Full');

    const racingTransport = delegateTransport(base, {
      subscribeSnapshot: async (handler) => {
        callOrder.push('subscribeSnapshot');
        pushEvent = handler;
        return () => {
          callOrder.push('unsubscribeSnapshot');
        };
      },
      getStudioSnapshot: async () => {
        callOrder.push('getStudioSnapshot');
        // 模拟事件推送在初始拉取返回前已先到达（revision=5）
        const newer = createMockSnapshot('V2Full');
        newer.revision = 5;
        newer.masterVolume = 15;
        pushEvent?.(newer);

        // 随后初始拉取才返回较旧的 revision=4
        const older = createMockSnapshot('V2Full');
        older.revision = 4;
        older.masterVolume = 8;
        return older;
      },
    });

    const logs = new LogsStore();
    const store = new DeviceStore({ transport: racingTransport, logs });
    await store.init();

    expect(callOrder.slice(0, 2)).toEqual(['subscribeSnapshot', 'getStudioSnapshot']);
    expect(store.snapshot.revision).toBe(5);
    expect(store.snapshot.masterVolume).toBe(15);

    store.destroy();
    expect(callOrder).toContain('unsubscribeSnapshot');
  });

  it('快速卸载（destroy）在 init 尚未完成时不会泄漏事件监听器', async () => {
    const unsubSpy = vi.fn();
    let resolveSubscribe!: (fn: () => void) => void;
    const base = new MockStudioTransport('V2Full');

    const slowTransport = delegateTransport(base, {
      subscribeSnapshot: () =>
        new Promise<() => void>((resolve) => {
          resolveSubscribe = resolve;
        }),
    });

    const store = new DeviceStore({ transport: slowTransport, logs: new LogsStore() });
    const initPromise = store.init();
    // 立即卸载，模拟组件快速销毁
    store.destroy();
    resolveSubscribe(unsubSpy);
    await initPromise;

    expect(unsubSpy).toHaveBeenCalledTimes(1);
  });

  it('原厂 1.2.5 轨道下硬锁止高频主音量与静音且绝不吞掉底层错误', async () => {
    const transport = new MockStudioTransport('Stock125');
    const setVolSpy = vi.spyOn(transport, 'setMasterVolume');
    const setMuteSpy = vi.spyOn(transport, 'setMute');
    const logs = new LogsStore();
    const store = new DeviceStore({ transport, logs });
    await store.init();

    expect(store.flashWearOnPreGain).toBe(true);
    expect(store.showStockFlashGuard).toBe(true);
    expect(store.assistantMood).toBe('guarding_flash');
    expect(store.canControlMasterVolume).toBe(false);
    expect(store.canControlBtGameMode).toBe(false);
    expect(store.canControlLedBlackout).toBe(false);

    await store.setMasterVolume(10);
    expect(setVolSpy).not.toHaveBeenCalled();
    expect(store.lastError?.code).toBe('FLASH_PROTECTION_BLOCKED');

    // toggleMute 与 setMasterVolume 对称，原厂 1.2.5 本地短路防 Flash 磨损
    store.clearError();
    const mutedOk = await store.toggleMute();
    expect(mutedOk).toBe(false);
    expect(setMuteSpy).not.toHaveBeenCalled();
    expect(store.lastError?.code).toBe('FLASH_PROTECTION_BLOCKED');

    // 不支持的能力（切源）也必须暴露 UNSUPPORTED_CAPABILITY 而非静默吞错
    await store.setInputSource('Optical');
    expect(store.lastError?.code).toBe('UNSUPPORTED_CAPABILITY');
    expect(logs.entries.some((e) => e.level === 'WARN')).toBe(true);
  });

  it('滑块 seq + 拖动指针锁 + single-flight 彻底防止拖动中途与松手回跳', async () => {
    vi.useFakeTimers();
    try {
      const base = new MockStudioTransport('V2Full');
      const resolvers: Array<() => void> = [];
      const sentVolumes: number[] = [];

      const slowVolTransport = delegateTransport(base, {
        setMasterVolume: (vol) => {
          sentVolumes.push(vol);
          return new Promise<StudioSnapshotDto>((resolve) => {
            resolvers.push(() => {
              void base.setMasterVolume(vol).then(resolve);
            });
          });
        },
      });

      const store = new DeviceStore({ transport: slowVolTransport, logs: new LogsStore() });
      await store.init();

      // 开始拖动主音量
      store.beginVolumeDrag();
      store.previewMasterVolume(6);
      expect(store.displayedVolume).toBe(6);

      // 节流到期触发第一次请求（vol=6）
      vi.advanceTimersByTime(60);
      expect(sentVolumes).toEqual([6]);

      // 拖动期间外部推送旧快照（vol=12），不得拉回滑块
      const externalSnap = createMockSnapshot('V2Full');
      externalSnap.revision = store.snapshot.revision + 1;
      externalSnap.masterVolume = 12;
      store.applySnapshot(externalSnap);
      expect(store.displayedVolume).toBe(6);

      // 继续拖到 14，此时旧请求（vol=6）返回
      store.previewMasterVolume(14);
      expect(store.displayedVolume).toBe(14);
      resolvers.shift()?.();
      for (let i = 0; i < 6; i++) {
        await Promise.resolve();
      }
      // 旧请求返回且仍在拖动中，绝不回跳到 6
      expect(store.displayedVolume).toBe(14);

      // 松手提交最终值 14
      const commitPromise = store.commitMasterVolume(14);
      // 持续推进微任务并释放全部挂起请求
      for (let i = 0; i < 12; i++) {
        while (resolvers.length > 0) {
          resolvers.shift()?.();
        }
        await Promise.resolve();
      }
      await commitPromise;

      expect(store.pendingVolume).toBeNull();
      expect(store.displayedVolume).toBe(14);
      expect(store.snapshot.masterVolume).toBe(14);
      store.destroy();
    } finally {
      vi.useRealTimers();
    }
  });

  it('离线态 Fail-Closed 全量禁用写入能力，V2Lite 与 LDAC/一拖二能力位严格对齐真机契约', async () => {
    // 1. 离线态：所有硬件写入能力必为 false，且不展示误导性 Stock125 护盘红框或 guarding_flash 助教状态
    const offlineStore = new DeviceStore({ logs: new LogsStore() });
    expect(offlineStore.isOnline).toBe(false);
    expect(offlineStore.showStockFlashGuard).toBe(false);
    expect(offlineStore.assistantMood).toBe('calm');
    expect(offlineStore.assistantMood).not.toBe('guarding_flash');
    expect(offlineStore.resolveAssistantMood('starlight-monitor')).toBe('calm');
    expect(offlineStore.resolveAssistantMood('sakura-sky')).toBe('calm');
    expect(offlineStore.canSwitchInput).toBe(false);
    expect(offlineStore.canControlMasterVolume).toBe(false);
    expect(offlineStore.canControlBtGameMode).toBe(false);
    expect(offlineStore.canControlLedBlackout).toBe(false);
    expect(offlineStore.canEditPeq).toBe(false);
    expect(offlineStore.canToggleLdac).toBe(false);
    expect(offlineStore.canTriggerDangerPowerOff).toBe(false);

    // 2. V2Lite 在线：支持切源/反转/UAC FU2，但禁用应用内音量滑块、60ms 游戏模式与熄屏
    const liteTransport = new MockStudioTransport('V2Lite');
    const liteStore = new DeviceStore({ transport: liteTransport, logs: new LogsStore() });
    await liteStore.init();
    expect(liteStore.isOnline).toBe(true);
    expect(liteStore.isV2LiteUacVolumeOnly).toBe(true);
    expect(liteStore.canControlMasterVolume).toBe(false);
    expect(liteStore.canControlBtGameMode).toBe(false);
    expect(liteStore.canControlLedBlackout).toBe(false);
    expect(liteStore.canSwitchInput).toBe(true);
    expect(liteStore.canReverseLr).toBe(true);

    // 3. V2Full 开启一拖二后自动禁用 LDAC 开关
    const fullTransport = new MockStudioTransport('V2Full');
    const fullStore = new DeviceStore({ transport: fullTransport, logs: new LogsStore() });
    await fullStore.init();
    expect(fullStore.canControlMasterVolume).toBe(true);
    expect(fullStore.canControlBtGameMode).toBe(true);
    expect(fullStore.canControlLedBlackout).toBe(true);
    expect(fullStore.canToggleLdac).toBe(true);

    await fullStore.setMultipointLabs(true, true, true);
    expect(fullStore.snapshot.multipointEnabled).toBe(true);
    expect(fullStore.canToggleLdac).toBe(false);
  });

  it('loadCommunityState 并发拉取时一个失败另一个成功，绝不互相清空 communityError 且不污染 lastError', async () => {
    const base = new MockStudioTransport('V2Full');
    const failingTransport = delegateTransport(base, {
      getCommunitySession: async () => {
        throw {
          code: 'TRANSPORT_IO',
          message: 'session unreachable',
          recoverable: true,
          details: { reason: 'community_network_error' },
        };
      },
      listCommunityPresets: async () => {
        await Promise.resolve();
        return base.listCommunityPresets();
      },
    });
    const store = new DeviceStore({ transport: failingTransport, logs: new LogsStore() });
    await store.init();
    await store.loadCommunityState();

    expect(store.communityPresets.length).toBeGreaterThan(0);
    expect(store.communityError?.details?.reason).toBe('community_network_error');
    expect(store.lastError).toBeNull();
  });

  it('应用社区预设调用单次原子 applyPeqBands 并自动计算非正防削波余量', async () => {
    const transport = new MockStudioTransport('V2Full');
    const applySpy = vi.spyOn(transport, 'applyPeqBands');
    const setBandSpy = vi.spyOn(transport, 'setPeqBand');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();

    await store.applyCommunityPreset(COMMUNITY_PRESETS[1]);

    expect(applySpy).toHaveBeenCalledTimes(1);
    expect(setBandSpy).not.toHaveBeenCalled();
    expect(store.snapshot.preGainDb).toBeLessThanOrEqual(0);
    expect(store.lastError).toBeNull();
  });

  it('AutoEQ 求解与 Equalizer APO 双向导入导出严格守住 <= 0 dB E-07 余量与 8 段上限', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();

    // AutoEQ 正常求解与应用
    const solution = await store.solveAutoEq({
      measurementText: SAMPLE_ROOM_FR_CSV,
      targetCurve: 'monitor',
      maxBoostDb: 6,
    });
    expect(solution).not.toBeNull();
    expect(solution?.bands).toHaveLength(8);
    expect(solution?.recommendedPreGainDb).toBeLessThanOrEqual(0);
    expect(solution?.rmsErrorAfterDb).toBeLessThanOrEqual(solution?.rmsErrorBeforeDb ?? 0);

    if (solution) {
      const applied = await store.applyAutoEqSolution(solution);
      expect(applied).toBe(true);
      expect(store.snapshot.preGainDb).toBeLessThanOrEqual(0);
    }

    // APO 含正值 Preamp 时强制钳位至 <= 0 dB
    const positiveApo = `Preamp: +4.5 dB\n${SAMPLE_APO_TEXT.split('\n').slice(1).join('\n')}`;
    const imported = await store.importApoText(positiveApo);
    expect(imported).not.toBeNull();
    expect(imported?.clampedPositivePreamp).toBe(true);
    expect(imported?.safePreGainDb).toBeLessThanOrEqual(0);
    expect(imported?.bands).toHaveLength(8);

    // 导出标准 APO 文本
    const exported = await store.exportCurrentApoText();
    expect(exported).toContain('Preamp:');
    expect(exported).toContain('Filter 1:');

    // V2Full（18 段上限）允许 9 段导入，但超过 18 段（19 段）必须拒绝并上报上限 18
    const nineBands = Array.from(
      { length: 9 },
      (_, i) => `Filter ${i + 1}: ON PK Fc ${100 * (i + 1)} Hz Gain -1.0 dB Q 1.0`,
    ).join('\n');
    const acceptedNine = await store.importApoText(nineBands);
    expect(acceptedNine?.activeBandCount).toBe(9);
    expect(acceptedNine?.bands).toHaveLength(9);

    const nineteenBands = Array.from(
      { length: 19 },
      (_, i) => `Filter ${i + 1}: ON PK Fc ${100 * (i + 1)} Hz Gain -1.0 dB Q 1.0`,
    ).join('\n');
    const rejected19 = await store.importApoText(nineteenBands);
    expect(rejected19).toBeNull();
    expect(store.lastError?.code).toBe('INVALID_ARGS');
    expect(store.lastError?.details?.expectedCount).toBe(18);
    expect(store.lastError?.details?.maxBands).toBe(18);

    // 切至 8 段设备（V2Lite）后，9 段必须拒绝并上报上限 8（绝不静默截断）
    await store.switchFirmwareTrackPreview('V2Lite');
    const rejected9OnLite = await store.importApoText(nineBands);
    expect(rejected9OnLite).toBeNull();
    expect(store.lastError?.code).toBe('INVALID_ARGS');
    expect(store.lastError?.details?.expectedCount).toBe(8);
  });

  it('蓝牙一拖二 Labs 强制 LDAC 互斥，且 HID 0x05 未二次确认必被拒绝', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();

    expect(store.snapshot.ldacEnabled).toBe(true);
    expect(store.telemetryCodecLabel).toBe('LDAC');

    // 未勾选关闭 LDAC 或未确认风险必须失败
    const blocked1 = await store.setMultipointLabs(true, true, false);
    expect(blocked1).toBe(false);
    expect(store.lastError?.code).toBe('INVALID_ARGS');
    expect(store.lastError?.details?.reason).toBe('multipoint_ldac_mutex');

    const blocked2 = await store.setMultipointLabs(true, false, true);
    expect(blocked2).toBe(false);
    expect(store.lastError?.details?.reason).toBe('multipoint_ldac_mutex');

    // 双重确认后成功开启一拖二并自动关闭 LDAC
    const enabled = await store.setMultipointLabs(true, true, true);
    expect(enabled).toBe(true);
    expect(store.snapshot.multipointEnabled).toBe(true);
    expect(store.snapshot.ldacEnabled).toBe(false);
    expect(store.snapshot.vu?.bt_codec).toBe(BT_CODEC_CODES.AAC);
    expect(store.telemetryCodecLabel).toBe('AAC');

    // HID 0x05 未确认必拒，确认后关机断连
    const unconfirmed = await store.clearBtPairAndPowerOff(false);
    expect(unconfirmed).toBe(false);
    expect(store.lastError?.code).toBe('INVALID_ARGS');
    expect(store.lastError?.details?.reason).toBe('dangerous_confirm_required');
    expect(store.snapshot.connected).toBe(true);

    const confirmed = await store.clearBtPairAndPowerOff(true);
    expect(confirmed).toBe(true);
    expect(store.snapshot.connected).toBe(false);
  });

  it('水月雨官方社区登录绝不向日志或会话泄露明文密码，并支持搜索、点赞与发布', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const store = new DeviceStore({ transport, logs });
    await store.init();
    await store.loadCommunityState();
    expect(store.communityPresets.length).toBeGreaterThanOrEqual(3);

    const secretPassword = 'SuperSecretPassword!999';
    const loggedIn = await store.loginCommunity({
      region: 'jp',
      authMode: 'password',
      account: 'auditor@example.com',
      secret: secretPassword,
    });
    expect(loggedIn).toBe(true);
    expect(store.communitySession.signedIn).toBe(true);
    expect(store.communitySession.region).toBe('jp');
    expect(JSON.stringify(store.communitySession)).not.toContain(secretPassword);
    expect(logs.entries.every((e) => !e.message.includes(secretPassword))).toBe(true);
    // 切号/切区会立即清空旧目录并在后台强制重拉，等待该次 refreshAll 收敛后再读预设
    await store.refreshCommunityAll();

    const first = store.communityPresets[0];
    const likesBefore = first.likes;
    await store.toggleCommunityLike(first.id);
    expect(store.communityPresets[0].likes).toBe(likesBefore + 1);

    const published = await store.publishCurrentPeqToCommunity({
      title: 'Studio Nearfield Test',
      summary: 'Flat 60cm desk check',
      tag: 'Nearfield',
      region: 'jp',
    });
    expect(published).not.toBeNull();
    expect(store.communityPresets[0].title).toBe('Studio Nearfield Test');

    await store.logoutCommunity();
    expect(store.communitySession.signedIn).toBe(false);
  });

  it('水月雨社区应用内邮箱注册、手机号密码拦截与官方网页跳转均不污染硬件状态且不泄露凭据', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const store = new DeviceStore({ transport, logs });
    await store.init();

    // 手机号 + 密码 -> 记录内联 communityAuthError，且绝不污染 hardwareError
    const phoneOk = await store.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: '13800138000',
      secret: 'DemoPass123',
    });
    expect(phoneOk).toBe(false);
    expect(store.communityAuthError?.details?.reason).toBe('community_phone_password_unsupported');
    expect(store.hardwareError).toBeNull();

    // 发送邮箱验证码 & 邮箱注册
    const sent = await store.sendCommunityEmailCode('cn', 'user@example.invalid');
    expect(sent).toBe(true);
    expect(store.communityAuthError).toBeNull();

    const secretPw = 'DemoPass123';
    const secretCode = '739104';
    const registered = await store.registerCommunity({
      region: 'cn',
      username: 'demo_listener',
      email: 'user@example.invalid',
      password: secretPw,
      code: secretCode,
    });
    expect(registered).not.toBeNull();
    expect(registered?.username).toBe('demo_listener');
    expect(store.lastActionNotice).toEqual({
      kind: 'community_registered',
      username: 'demo_listener',
    });
    expect(
      logs.entries.every((e) => !e.message.includes(secretPw) && !e.message.includes(secretCode)),
    ).toBe(true);

    // 用户名登录成功后优先展示真实 nickname
    const signedIn = await store.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'demo_listener',
      secret: secretPw,
    });
    expect(signedIn).toBe(true);
    expect(store.hubAccountName).toBe('demo_listener');

    // 打开官方网页返回白名单 URL
    const webUrl = await store.openCommunityWeb('jp');
    expect(webUrl).toBe('https://hub.moondrop.co.jp/');
    expect(store.lastActionNotice).toEqual({ kind: 'community_web_opened' });
  });

  it('免拆调试台 I2C 与 RAM 快照仅在 v2-debug 轨道开放，非 debug 轨道显式报错', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();

    expect(store.isDebugTrack).toBe(false);
    const deniedI2c = await store.readAcmI2cRegister('0x58', 0x04, 0x07);
    expect(deniedI2c).toBeNull();
    expect(store.lastError?.code).toBe('UNSUPPORTED_CAPABILITY');

    await store.switchFirmwareTrackPreview('V2Debug');
    expect(store.isDebugTrack).toBe(true);

    const reg = await store.writeAcmI2cRegister('0x5C', 0x04, 0x07, 0x42);
    expect(reg?.valueHex).toBe('0x42');

    const ram = await store.readDebugRamSnapshot();
    expect(ram).not.toBeNull();
    expect(ram?.firmwareTrack).toBe('V2Debug');
    expect(store.debugRegisters.some((r) => r.busAddress === '0x5C' && r.valueHex === '0x42')).toBe(
      true,
    );
  });

  it('Linux USB 权限四态检测、一键授权（成功/取消/无 pkexec）与托盘导航事件完整闭环', async () => {
    const transport = new MockStudioTransport('V2Full');
    transport.setMockLinuxUsbPermission({
      supported: true,
      state: 'permission_denied',
      ruleInstalled: false,
      rulePath: null,
      deviceDetected: true,
      hidrawNodes: ['/dev/hidraw4'],
      pkexecAvailable: true,
    });
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();
    await store.refreshLinuxUsbPermission();
    expect(store.linuxUsbPermission?.state).toBe('permission_denied');

    // 用户取消系统授权弹窗：不报硬件错误，发出取消提示
    transport.setMockLinuxUsbAuthMode('cancel');
    const cancelled = await store.installLinuxUdevRules();
    expect(cancelled?.cancelled).toBe(true);
    expect(cancelled?.authorized).toBe(false);
    expect(store.lastActionNotice).toEqual({ kind: 'linux_usb_auth_cancelled' });
    expect(store.hardwareError).toBeNull();

    // 用户确认授权：状态升级为 authorized 并刷新快照
    transport.setMockLinuxUsbAuthMode('authorize');
    const ok = await store.installLinuxUdevRules();
    expect(ok?.authorized).toBe(true);
    expect(store.linuxUsbPermission?.state).toBe('authorized');
    expect(store.linuxUsbPermission?.ruleInstalled).toBe(true);

    // 托盘触发 focusMainWindowTab('settings') 经 studio://navigate 切至设置页
    await store.focusMainWindowTab('settings');
    expect(store.activeSection).toBe('settings');
    expect(transport.getLastFocusedTab()).toBe('settings');

    // pkexec 不可用时返回可恢复结构化错误
    transport.setMockLinuxUsbAuthMode('pkexec_unavailable');
    const unavailable = await store.installLinuxUdevRules();
    expect(unavailable).toBeNull();
    expect(store.lastError?.details?.reason).toBe('linux_pkexec_unavailable');
    store.destroy();
  });

  it('社区 HTTP 错误仅落社区内联横幅，绝不污染全局 lastError / Toast / hardwareError 硬件状态灯', async () => {
    const base = new MockStudioTransport('V2Full');
    const failingCommunityTransport = Object.create(base) as MockStudioTransport;
    failingCommunityTransport.subscribeSnapshot = (h) => base.subscribeSnapshot(h);
    failingCommunityTransport.subscribeNavigate = (h) => base.subscribeNavigate(h);
    failingCommunityTransport.subscribeOtaExitBlocked = (h) => base.subscribeOtaExitBlocked(h);
    failingCommunityTransport.getStudioSnapshot = () => base.getStudioSnapshot();
    failingCommunityTransport.getLinuxUsbPermissionStatus = () =>
      base.getLinuxUsbPermissionStatus();
    failingCommunityTransport.getCommunitySession = () => base.getCommunitySession();
    failingCommunityTransport.listCommunityPresets = async () => {
      throw {
        code: 'TRANSPORT_IO',
        message: 'MOONDROP Hub HTTP 502',
        recoverable: true,
        details: { reason: 'community_network_error' },
      };
    };

    const toast = new ToastStore();
    const store = new DeviceStore({
      transport: failingCommunityTransport,
      logs: new LogsStore(),
      toast,
    });
    await store.init();
    await store.loadCommunityState();

    // 社区错误留在 communityError 供 CommunityGallery 局部横幅展示，不重复塞入全局 lastError 或 Toast
    expect(store.communityError?.details?.reason).toBe('community_network_error');
    expect(store.lastError).toBeNull();
    expect(store.hardwareError).toBeNull();
    expect(toast.items).toHaveLength(0);
    toast.destroy();
    store.destroy();
  });

  it('消费 studio://ota-exit-blocked 事件：切回固件页并推送明确警示胶囊', async () => {
    const transport = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const toast = new ToastStore();
    const store = new DeviceStore({ transport, logs: new LogsStore(), toast });
    await store.init();

    store.activeSection = 'console';
    transport.emitOtaExitBlocked({
      reason: 'ota_in_progress',
      phase: 'post_commit_hold',
      blocksSent: 1_674,
      totalBlocks: 1_674,
      holdRemainingMs: 3_600,
      minPostCommitHoldMs: 5_000,
    });

    expect(store.activeSection).toBe('firmware');
    expect(store.lastOtaExitBlockedEvent?.phase).toBe('post_commit_hold');
    expect(toast.items).toHaveLength(1);
    expect(toast.items[0]?.tone).toBe('warning');
    expect(toast.items[0]?.content).toEqual({
      kind: 'ota_exit_blocked',
      holdRemainingMs: 3_600,
    });

    toast.destroy();
    store.destroy();
  });

  it('ToastStore 严守最多 3 条上限、分级自动消失与 hover/focus 暂停恢复倒计时', () => {
    vi.useFakeTimers();
    try {
      const toast = new ToastStore();

      const id1 = toast.pushNotice({ kind: 'snapshot_refreshed' });
      const id2 = toast.pushNotice({ kind: 'input_switched', input: 'Usb' });
      const id3 = toast.pushNotice({ kind: 'lr_reverse_changed', reversed: true });
      expect(toast.items).toHaveLength(3);

      // 第 4 条入队时必须淘汰最旧第 1 条，始终不超过 3 条
      const id4 = toast.pushSecretQuote(2);
      expect(toast.items).toHaveLength(3);
      expect(toast.items.map((item) => item.id)).toEqual([id2, id3, id4]);
      expect(toast.items.some((item) => item.id === id1)).toBe(false);

      // hover 暂停第 2 条（2800ms），推进 1000ms 后暂停再推进 4000ms 仍保持展示
      vi.advanceTimersByTime(1_000);
      toast.pause(id2);
      vi.advanceTimersByTime(4_000);
      expect(toast.items.some((item) => item.id === id2)).toBe(true);

      // 移开恢复倒计时：剩余 ~1800ms 内仍存在，超过后自动消失
      toast.resume(id2);
      vi.advanceTimersByTime(1_500);
      expect(toast.items.some((item) => item.id === id2)).toBe(true);
      vi.advanceTimersByTime(400);
      expect(toast.items.some((item) => item.id === id2)).toBe(false);

      // 声学便签（5500ms）已过 5000 + 1900ms 应早已自动消失
      expect(toast.items).toHaveLength(0);
      toast.destroy();
    } finally {
      vi.useRealTimers();
    }
  });

  it('回归 P0-1 / P0-2 / P1-3 / P1-4：收藏原地合并、void 删帖、工作台草稿发布与 tag.uuid 传参', async () => {
    const base = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const listSpy = vi.spyOn(base, 'listCommunityPresets');
    const publishSpy = vi.spyOn(base, 'publishCommunityPreset');
    const deleteSpy = vi.spyOn(base, 'deleteCommunityPreset');

    const store = new DeviceStore({ transport: base, logs: new LogsStore() });
    await store.init();
    await store.refreshCommunityAll();
    await store.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'contract_tester',
      secret: 'Pass123456',
    });
    await store.refreshCommunityAll();

    // toggleCommunityFavorite 仅原地合并 favorited/favoritesCount，绝不抹除原有预设元数据
    const original = JSON.parse(
      JSON.stringify(store.communityPresets[0]),
    ) as (typeof store.communityPresets)[0];
    const favBefore = store.communitySession.favoritesCount ?? 0;
    const favOk = await store.toggleCommunityFavorite(original.id);
    expect(favOk).toBe(true);
    expect(store.communityPresets[0].favorited).toBe(!original.favorited);
    expect(store.communityPresets[0].favoritesCount).toBe(
      original.favoritesCount + (original.favorited ? -1 : 1),
    );
    expect(store.communityPresets[0].title).toBe(original.title);
    expect(store.communityPresets[0].author).toBe(original.author);
    expect(store.communityPresets[0].bands).toEqual(original.bands);
    expect(store.communitySession.favoritesCount).toBe(favBefore + (original.favorited ? -1 : 1));

    // 传入 overridePayload 时使用工作台草稿而非旧硬件快照，且强制钳位正值 preGainDb <= 0
    const draftBands = store.snapshot.peqBands.map((b, idx) => ({
      ...b,
      gain_db: idx === 0 ? 4.5 : idx === 1 ? -2.5 : 0,
    }));
    const published = await store.publishCurrentPeqToCommunity(
      {
        title: 'Workbench Draft Curve',
        summary: 'Unsaved local draft',
        tag: 'VDSF',
        region: 'cn',
      },
      {
        bands: draftBands,
        preGainDb: 3.0,
      },
    );
    expect(published).not.toBeNull();
    expect(publishSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({
        title: 'Workbench Draft Curve',
        preGainDb: 0,
        bands: draftBands,
      }),
    );
    expect(published?.bands[0].gain_db).toBe(4.5);
    expect(published?.bands[1].gain_db).toBe(-2.5);
    expect(store.communitySession.publishedCount).toBe(1);

    // deleteCommunityPreset 返回 void（undefined）时，deleteMyCommunityPreset 返回 true 并更新本地状态
    if (published) {
      const deleted = await store.deleteMyCommunityPreset(published.id);
      expect(deleted).toBe(true);
      expect(deleteSpy).toHaveBeenCalledWith(published.id);
      expect(store.communityPresets.some((p) => p.id === published.id)).toBe(false);
      expect(store.communitySession.publishedCount).toBe(0);
    }

    // 按标签 title 或 uuid 选中均规范化为 tag.uuid 传给 listCommunityPresets({ tagId })
    const vdsfTag = store.communityTags.find((t) => t.title === 'VDSF');
    expect(vdsfTag).toBeDefined();
    if (vdsfTag) {
      store.setCommunityTag(vdsfTag.title);
      expect(store.communitySelectedTag).toBe(vdsfTag.uuid);
      await store.searchCommunityPresets();
      expect(listSpy).toHaveBeenLastCalledWith(
        expect.objectContaining({
          query: null,
          tagId: vdsfTag.uuid,
          page: 1,
          sort: 'downloads',
        }),
      );
      expect(store.sortedCommunityPresets.length).toBeGreaterThan(0);
      expect(
        store.sortedCommunityPresets.every(
          (p) => p.tag === vdsfTag.title || p.tags.includes(vdsfTag.title),
        ),
      ).toBe(true);
    }

    store.destroy();
  });

  it('相对音量步进与静音翻转在 V2Full 100 档精确钳位，在 Stock125 触发 ADR-002 锁止', async () => {
    const fullTransport = new MockStudioTransport('V2Full');
    const fullStore = new DeviceStore({ transport: fullTransport, logs: new LogsStore() });
    await fullStore.init();

    const startVol = fullStore.snapshot.masterVolume;
    expect(fullStore.snapshot.masterVolumeMax).toBe(100);
    expect(await fullStore.stepMasterVolume(5)).toBe(true);
    expect(fullStore.snapshot.masterVolume).toBe(Math.min(100, startVol + 5));

    expect(await fullStore.stepMasterVolume(-1)).toBe(true);
    expect(fullStore.snapshot.masterVolume).toBe(Math.min(100, startVol + 5) - 1);

    // 连续步进到上限 100 不越界
    expect(await fullStore.setMasterVolume(98)).toBe(true);
    expect(await fullStore.stepMasterVolume(5)).toBe(true);
    expect(fullStore.snapshot.masterVolume).toBe(100);
    expect(fullStore.snapshot.volumeDb).toBeCloseTo(0.0, 5);

    // 连续步进到下限 0 不越界
    expect(await fullStore.setMasterVolume(2)).toBe(true);
    expect(await fullStore.stepMasterVolume(-5)).toBe(true);
    expect(fullStore.snapshot.masterVolume).toBe(0);
    expect(fullStore.snapshot.volumeDb).toBeCloseTo(-50.0, 5);

    // 静音翻转
    expect(await fullStore.toggleMute()).toBe(true);
    expect(fullStore.snapshot.muted).toBe(true);
    expect(await fullStore.toggleMute()).toBe(true);
    expect(fullStore.snapshot.muted).toBe(false);

    // 原厂 1.2.5 下相对步进同样受 ADR-002 硬锁止
    const stockTransport = new MockStudioTransport('Stock125');
    const stepSpy = vi.spyOn(stockTransport, 'stepMasterVolume');
    const stockStore = new DeviceStore({ transport: stockTransport, logs: new LogsStore() });
    await stockStore.init();
    expect(await stockStore.stepMasterVolume(1)).toBe(false);
    expect(stepSpy).not.toHaveBeenCalled();
    expect(stockStore.lastError?.code).toBe('FLASH_PROTECTION_BLOCKED');
  });

  it('动态主音量辅助函数同时覆盖 100 档精细模式（-50..0 dB）与旧版 16 档（-45..0 dB）', async () => {
    expect(volumeStepToDb(0, 100)).toBeCloseTo(-50.0, 5);
    expect(volumeStepToDb(1, 100)).toBeCloseTo(-49.5, 5);
    expect(volumeStepToDb(50, 100)).toBeCloseTo(-25.0, 5);
    expect(volumeStepToDb(75, 100)).toBeCloseTo(-12.5, 5);
    expect(volumeStepToDb(100, 100)).toBeCloseTo(0.0, 5);
    expect(volumeStepToDb(0, 16)).toBeCloseTo(-45.0, 5);
    expect(volumeStepToDb(8, 16)).toBeCloseTo(-22.5, 5);
    expect(volumeStepToDb(16, 16)).toBeCloseTo(0.0, 5);

    expect(computeSteppedVolume(98, 5, 100)).toBe(100);
    expect(computeSteppedVolume(14, 5, 16)).toBe(16);
    expect(computeSteppedVolume(2, -5, 100)).toBe(0);

    expect(getAbsoluteVolumeQuickTargets(100).map((t) => [t.step, t.label])).toEqual([
      [25, '25%'],
      [50, '50%'],
      [75, '75%'],
      [100, '100%'],
    ]);
    expect(getAbsoluteVolumeQuickTargets(16).map((t) => [t.step, t.label])).toEqual([
      [4, '25% (4)'],
      [8, '50% (8)'],
      [12, '75% (12)'],
      [16, '100% (16)'],
    ]);

    expect(getVolumeStepDeltas(100, false)).toEqual([-5, -1, 1, 5]);
    expect(getVolumeStepDeltas(100, true)).toEqual([-10, -5, -1, 1, 5, 10]);
    expect(getVolumeStepDeltas(16, false)).toEqual([-2, -1, 1, 2]);
    expect(getVolumeStepDeltas(16, true)).toEqual([-3, -2, -1, 1, 2, 3]);

    expect(getVolumeScaleTicks(100).map((t) => t.desktopLabel)).toEqual([
      '-50.0 dB (0)',
      '-37.5 dB (25)',
      '-25.0 dB (50)',
      '-12.5 dB (75)',
      '0.0 dB (100)',
    ]);
    expect(getVolumeScaleTicks(16).map((t) => t.desktopLabel)).toEqual([
      '-45.0 dB (0)',
      '-33.8 dB (4)',
      '-22.5 dB (8)',
      '-11.3 dB (12)',
      '0.0 dB (16)',
    ]);

    const transport = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();
    store.previewMasterVolume(86);
    expect(store.displayedVolume).toBe(86);
    store.previewMasterVolume(120);
    expect(store.displayedVolume).toBe(100);

    store.snapshot = { ...store.snapshot, masterVolumeMax: 16, masterVolume: 12 };
    store.previewMasterVolume(86);
    expect(store.displayedVolume).toBe(16);
    store.destroy();
  });

  it('策略驱动开关持久化模式：双模式自由切换，强制仅临时开关拒绝持久保存', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();

    // 双模式开关（LED）切换为临时生效后，下发 led.persist === false
    expect(store.setSwitchPersistenceMode('led_state', 'temporary')).toBe(true);
    expect(await store.updateLed({ brightness: 120 })).toBe(true);
    expect(store.snapshot.led.persist).toBe(false);

    // 切换回持久保存后，下发 led.persist === true
    expect(store.setSwitchPersistenceMode('led_state', 'persistent')).toBe(true);
    expect(await store.updateLed({ brightness: 180 })).toBe(true);
    expect(store.snapshot.led.persist).toBe(true);

    // 强制仅临时开关（mono_downmix / off_timer / debug_proxy）在 Store 层拒绝设为 persistent
    expect(store.setSwitchPersistenceMode('mono_downmix', 'persistent')).toBe(false);
    expect(store.setSwitchPersistenceMode('off_timer', 'persistent')).toBe(false);
    expect(store.setSwitchPersistenceMode('debug_proxy', 'persistent')).toBe(false);
    expect(store.getSwitchPersistenceMode('mono_downmix')).toBe('temporary');

    // 倒计时关机通过临时策略生效
    expect(await store.updateOffTimer(true, 30)).toBe(true);
    expect(store.snapshot.sleep.off_timer_enabled).toBe(true);
    expect(store.snapshot.sleep.off_timer_minutes).toBe(30);

    // 绕过 Store 直接向传输层发送对强制仅临时开关的 persistent 请求，后端同样 Fail-Closed 拒绝
    await expect(
      transport.setSwitchWithPersistence({
        action: { switchId: 'mono_downmix', enabled: true },
        persistence: 'persistent',
      }),
    ).rejects.toMatchObject({
      code: 'INVALID_ARGS',
      details: { reason: 'switch_persistence_temporary_only' },
    });
  });

  it('W10 P0-3: setBootDefaultInput 与 setMultipointLabs 必须经 setSwitchWithPersistence 尊重临时/持久模式', async () => {
    const transport = new MockStudioTransport('V2Full');
    const switchSpy = vi.spyOn(transport, 'setSwitchWithPersistence');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();

    expect(store.setSwitchPersistenceMode('boot_default_input', 'temporary')).toBe(true);
    await store.setBootDefaultInput('Optical');
    expect(switchSpy).toHaveBeenLastCalledWith({
      action: { switchId: 'boot_default_input', bootDefaultSource: 'Optical' },
      persistence: 'temporary',
    });

    expect(store.setSwitchPersistenceMode('multipoint_labs', 'temporary')).toBe(true);
    expect(await store.setMultipointLabs(true, true, true)).toBe(true);
    expect(switchSpy).toHaveBeenLastCalledWith({
      action: {
        switchId: 'multipoint_labs',
        enabled: true,
        acknowledgeLabsRisk: true,
        disableLdacAutomatically: true,
      },
      persistence: 'temporary',
    });
  });

  it('W10 P0-1 / P2-1: 纯 BLE 下禁用 canControlOffTimer 并强制 lr_reverse 仅支持持久模式', async () => {
    const base = new MockStudioTransport('V2Full');
    const bleSnap = createMockSnapshot('V2Full');
    bleSnap.transportMode = 'ble_gaia';
    bleSnap.canControlOffTimer = false;
    const bleTransport = delegateTransport(base, {
      getStudioSnapshot: async () => bleSnap,
    });

    const store = new DeviceStore({ transport: bleTransport, logs: new LogsStore() });
    await store.init();

    expect(store.canControlAutoSleep).toBe(true);
    expect(store.canControlOffTimer).toBe(false);
    expect(store.isPureBleConnection).toBe(true);
    expect(store.setSwitchPersistenceMode('lr_reverse', 'temporary')).toBe(false);
    expect(store.getSwitchPersistenceMode('lr_reverse')).toBe('persistent');
  });

  it('v2-lite 全栈功能矩阵与边界隔离：UAC FU2、5 路切源、LR 仅持久、off_timer USB/BLE 双态与 v2-full/debug 隔离', async () => {
    // 1. v2-lite USB 形态
    const usbTransport = new MockStudioTransport('V2Lite');
    const usbStore = new DeviceStore({ transport: usbTransport, logs: new LogsStore() });
    await usbStore.init();

    // UAC1 FU2 提示位与无误导 Flash Guard
    expect(usbStore.isV2LiteUacVolumeOnly).toBe(true);
    expect(usbStore.showStockFlashGuard).toBe(false);
    expect(usbStore.canControlMasterVolume).toBe(false);

    // 5 路输入直切
    expect(usbStore.canSwitchInput).toBe(true);
    for (const src of ['Bluetooth', 'Usb', 'Aux', 'Optical', 'Coax'] as const) {
      await usbStore.setInputSource(src);
      expect(usbStore.snapshot.inputSource).toBe(src);
    }

    // LR_REVERSE 严格 PersistentOnly
    expect(usbStore.canReverseLr).toBe(true);
    expect(usbStore.setSwitchPersistenceMode('lr_reverse', 'temporary')).toBe(false);
    expect(usbStore.getSwitchPersistenceMode('lr_reverse')).toBe('persistent');
    await usbStore.toggleLrReverse();
    expect(usbStore.snapshot.lrReverse).toBe(true);

    // off_timer (HID 0x2E)：v2-lite USB 下允许启停（TemporaryOnly）
    expect(usbStore.canControlOffTimer).toBe(true);
    expect(await usbStore.updateOffTimer(true, 30)).toBe(true);
    expect(usbStore.snapshot.sleep.off_timer_enabled).toBe(true);
    expect(usbStore.snapshot.sleep.off_timer_minutes).toBe(30);
    expect(await usbStore.updateOffTimer(false, 0)).toBe(true);
    expect(usbStore.snapshot.sleep.off_timer_enabled).toBe(false);

    // v2-full / v2-debug 独占功能全部干净关闭，零死控件
    expect(usbStore.canControlAutoSleep).toBe(false);
    expect(usbStore.canControlLedRgb).toBe(false);
    expect(usbStore.canControlLedBlackout).toBe(false);
    expect(usbStore.canControlBtGameMode).toBe(false);
    expect(usbStore.canControlBootConfig).toBe(false);
    expect(usbStore.canControlBalanceAndMono).toBe(false);
    expect(usbStore.canUseBtAdvanced).toBe(false);
    expect(usbStore.isDebugTrack).toBe(false);

    // 2. v2-lite 纯 BLE 形态：canControlOffTimer 禁用，直接调用 off_timer 返回 hid_not_connected
    const bleBase = new MockStudioTransport('V2Lite');
    const bleSnap = createMockSnapshot('V2Lite');
    bleSnap.transportMode = 'ble_gaia';
    bleSnap.canControlOffTimer = false;
    Object.assign(bleBase as unknown as { state: typeof bleSnap }, { state: bleSnap });
    const bleStore = new DeviceStore({ transport: bleBase, logs: new LogsStore() });
    await bleStore.init();

    expect(bleStore.canControlOffTimer).toBe(false);
    expect(bleStore.isPureBleConnection).toBe(true);
    expect(await bleStore.updateOffTimer(true, 15)).toBe(false);
    expect(bleStore.lastError?.details?.reason).toBe('hid_not_connected');
  });

  it('BLE GAIA 与 USB 均支持社区预设硬件写入、失败仅发 1 条错误 Toast、递增下载量并支持服务端排序与分页', async () => {
    // 1. 离线态 canWritePeqHardware 为 false；在线 BLE GAIA (v2-full & Stock125) 均具备真实 F5 PEQ 写入能力 -> true
    const offlineStore = new DeviceStore({ logs: new LogsStore() });
    expect(offlineStore.canWritePeqHardware).toBe(false);

    const stockBleBase = new MockStudioTransport('Stock125');
    const stockBleSnap = createMockSnapshot('Stock125');
    stockBleSnap.transportMode = 'ble_gaia';
    stockBleSnap.canControlOffTimer = false;
    const stockBleTransport = delegateTransport(stockBleBase, {
      getStudioSnapshot: async () => stockBleSnap,
    });
    const stockBleStore = new DeviceStore({ transport: stockBleTransport, logs: new LogsStore() });
    await stockBleStore.init();
    expect(stockBleStore.canWritePeqHardware).toBe(true);
    stockBleStore.destroy();

    const bleBase = new MockStudioTransport('V2Full');
    const bleSnap = createMockSnapshot('V2Full');
    bleSnap.transportMode = 'ble_gaia';
    bleSnap.canControlOffTimer = false;
    const bleTransport = delegateTransport(bleBase, {
      getStudioSnapshot: async () => bleSnap,
      applyPeqBands: async () => {
        throw {
          code: 'TRANSPORT_IO',
          message: 'BLE GAIA PEQ write timed out',
          recoverable: true,
          details: { reason: 'ble_timeout' },
        };
      },
    });

    const toast = new ToastStore();
    const bleStore = new DeviceStore({ transport: bleTransport, logs: new LogsStore(), toast });
    await bleStore.init();
    await bleStore.loadCommunityState();

    expect(bleStore.canEditPeq).toBe(true);
    expect(bleStore.canWritePeqHardware).toBe(true);

    // 底层 applyPeqBands 报错时仅产生 1 条 error Toast，绝不再追加第二条 community_preset_failed warning Toast
    const remotePreset = bleStore.communityPresets[0];
    expect(remotePreset).toBeDefined();
    if (remotePreset) {
      const ok = await bleStore.applyRemoteCommunityPreset(remotePreset);
      expect(ok).toBe(false);
      expect(toast.items).toHaveLength(1);
      expect(toast.items[0]?.tone).toBe('error');
      expect(toast.items[0]?.content.kind).toBe('error');
      expect(bleStore.lastActionNotice).toBeNull();
    }

    // 2. USB / 预览在线态：严格尊重 peq_profile 临时/持久策略，并在写入成功后上报下载计数
    toast.clear();
    const usbTransport = new MockStudioTransport('V2Full');
    const applySpy = vi.spyOn(usbTransport, 'applyPeqBands');
    const recordDlSpy = vi.spyOn(usbTransport, 'recordCommunityDownload');
    const listSpy = vi.spyOn(usbTransport, 'listCommunityPresets');
    const usbStore = new DeviceStore({ transport: usbTransport, logs: new LogsStore(), toast });
    await usbStore.init();
    await usbStore.loadCommunityState();

    expect(usbStore.canWritePeqHardware).toBe(true);
    expect(usbStore.setSwitchPersistenceMode('peq_profile', 'temporary')).toBe(true);

    const preset = usbStore.communityPresets[0];
    if (preset) {
      const downloadsBefore = preset.downloads;
      const tempOk = await usbStore.applyRemoteCommunityPreset(preset);
      expect(tempOk).toBe(true);
      expect(applySpy).toHaveBeenLastCalledWith(preset.bands, expect.any(Number), false);
      expect(recordDlSpy).toHaveBeenCalledWith(preset.id);
      expect(usbStore.communityPresets[0].downloads).toBe(downloadsBefore + 1);

      expect(usbStore.setSwitchPersistenceMode('peq_profile', 'persistent')).toBe(true);
      const persistOk = await usbStore.applyRemoteCommunityPreset(preset);
      expect(persistOk).toBe(true);
      expect(applySpy).toHaveBeenLastCalledWith(preset.bands, expect.any(Number), true);
    }

    // 3. 切换排序维度与精选范围时，重新向服务端传递 sort 与 featuredOnly 参数
    usbStore.setCommunitySort('likes');
    await Promise.resolve();
    expect(listSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ sort: 'likes', page: 1, featuredOnly: null }),
    );
    usbStore.setCommunityScope('featured');
    await Promise.resolve();
    expect(listSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ sort: 'likes', page: 1, featuredOnly: true }),
    );

    // 4. 收藏成功即使服务端返回 0 也不出现「★ 0」矛盾态
    const zeroFavTransport = delegateTransport(new MockStudioTransport('V2Full'), {
      toggleCommunityFavorite: async () => ({ favorited: true, favoritesCount: 0 }),
    });
    const favStore = new DeviceStore({ transport: zeroFavTransport, logs: new LogsStore() });
    await favStore.init();
    await favStore.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'fav_tester',
      secret: 'Pass123456',
    });
    await favStore.loadCommunityState();
    const targetFav = favStore.communityPresets[0];
    if (targetFav) {
      await favStore.toggleCommunityFavorite(targetFav.id);
      expect(favStore.communityPresets[0].favorited).toBe(true);
      expect(favStore.communityPresets[0].favoritesCount).toBeGreaterThanOrEqual(1);
    }

    toast.destroy();
    favStore.destroy();
    bleStore.destroy();
    usbStore.destroy();
  });

  it('社区默认按下载量排序、切到收藏拉取远端 listCommunityFavorites 且取消收藏即时移出', async () => {
    window.localStorage.clear();
    const base = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const firstPage = await base.listCommunityPresets();
    const firstPagePresets = firstPage.items;
    const extraRemoteFavorite = {
      ...firstPagePresets[0],
      id: 'remote-fav-page-2-only',
      title: 'Page 2 Remote Favorite',
      downloads: 9_999,
      favorited: true,
      favoritesCount: 77,
    };

    const remoteFavoritesState = [extraRemoteFavorite];
    const listFavoritesSpy = vi.fn(async () => remoteFavoritesState.map((p) => structuredClone(p)));
    const toggleFavoriteSpy = vi.fn(async (presetId: string) => {
      const idx = remoteFavoritesState.findIndex((p) => p.id === presetId);
      if (idx >= 0) {
        remoteFavoritesState.splice(idx, 1);
        return { favorited: false, favoritesCount: 76 };
      }
      return base.toggleCommunityFavorite(presetId);
    });

    const transport = delegateTransport(base, {
      listCommunityFavorites: listFavoritesSpy,
      toggleCommunityFavorite: toggleFavoriteSpy,
    });

    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();
    await store.loadCommunityState();

    // 1. 默认排序必须为 downloads，且结果按下载量降序排列
    expect(store.communitySort).toBe('downloads');
    const downloadsOrder = store.sortedCommunityPresets.map((item) => item.downloads);
    for (let i = 1; i < downloadsOrder.length; i++) {
      expect(downloadsOrder[i - 1]).toBeGreaterThanOrEqual(downloadsOrder[i]);
    }

    // 2. 登录并切到 favorites 视图，自动调用远端 listCommunityFavorites
    await store.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'fav_manager',
      secret: 'Pass123456',
    });
    store.setCommunityScope('favorites');
    await store.refreshFavoriteCommunityPresets();

    expect(listFavoritesSpy).toHaveBeenCalled();
    expect(store.hasLoadedFavoritePresets).toBe(true);
    expect(store.favoriteCommunityPresets.map((p) => p.id)).toContain(extraRemoteFavorite.id);
    expect(store.sortedCommunityPresets.map((p) => p.id)).toContain(extraRemoteFavorite.id);

    // 切回 all 视图不应被仅在收藏列表中的第 2 页条目污染
    store.setCommunityScope('all');
    expect(store.sortedCommunityPresets.some((p) => p.id === extraRemoteFavorite.id)).toBe(false);

    // 3. 在 favorites 视图取消收藏，立即从 favoriteCommunityPresets 与列表移出
    store.setCommunityScope('favorites');
    expect(store.sortedCommunityPresets.map((p) => p.id)).toContain(extraRemoteFavorite.id);
    const toggled = await store.toggleCommunityFavorite(extraRemoteFavorite.id);
    expect(toggled).toBe(true);
    expect(toggleFavoriteSpy).toHaveBeenCalledWith(extraRemoteFavorite.id);
    expect(store.favoriteCommunityPresets.some((p) => p.id === extraRemoteFavorite.id)).toBe(false);
    expect(store.sortedCommunityPresets.some((p) => p.id === extraRemoteFavorite.id)).toBe(false);
    expect(store.isPresetFavorited(extraRemoteFavorite.id)).toBe(false);

    // 4. 清理失效本机收藏 ID
    store.localFavoriteIds = ['non-existent-stale-id', firstPagePresets[0].id];
    expect(store.staleLocalFavoriteCount).toBe(1);
    expect(store.pruneStaleLocalFavorites()).toBe(1);
    expect(store.localFavoriteIds).toEqual([firstPagePresets[0].id]);
    expect(store.staleLocalFavoriteCount).toBe(0);

    store.destroy();
  });

  it('绝对音量与相对音量双模式：支持模式切换、持久化策略、unmuteOnUp 透传与跨窗 L2 存储同步', async () => {
    const transport = new MockStudioTransport('V2Full');
    const setVolSpy = vi.spyOn(transport, 'setMasterVolume');
    const stepVolSpy = vi.spyOn(transport, 'stepMasterVolume');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    const peerStore = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();
    await peerStore.init();

    // 默认为绝对音量模式、相对调大自动取消静音、主音量持久化默认临时生效
    expect(store.volumeControlMode).toBe('absolute');
    expect(store.volumeUnmuteOnUp).toBe(true);
    expect(store.getSwitchPersistenceMode('master_volume')).toBe('temporary');

    // 1. 绝对音量提交默认 persist=false（零落盘）
    expect(await store.commitMasterVolume(8)).toBe(true);
    expect(setVolSpy).toHaveBeenLastCalledWith(8, false);
    expect(transport.getPersistedMasterVolume()).toBeNull();

    // 切换主音量策略为 persistent 后，commitMasterVolume 透传 persist=true
    expect(store.setSwitchPersistenceMode('master_volume', 'persistent')).toBe(true);
    expect(await store.commitMasterVolume(11)).toBe(true);
    expect(setVolSpy).toHaveBeenLastCalledWith(11, true);
    expect(transport.getPersistedMasterVolume()).toBe(11);

    // 2. 切换至相对音量模式与关闭 unmuteOnUp，均落盘 L2 app_kv_state 并广播同步到另一窗口
    store.setVolumeControlMode('relative');
    store.setVolumeUnmuteOnUp(false);
    await new Promise((r) => setTimeout(r, 10));
    expect(store.volumeControlMode).toBe('relative');
    expect(store.volumeUnmuteOnUp).toBe(false);
    expect(peerStore.volumeControlMode).toBe('relative');
    expect(peerStore.volumeUnmuteOnUp).toBe(false);

    // 静音状态下执行 +2 相对步进，unmuteOnUp=false 保留静音态并记录增量回执
    expect(await store.toggleMute()).toBe(true);
    expect(store.snapshot.muted).toBe(true);
    expect(await store.stepMasterVolume(2)).toBe(true);
    expect(stepVolSpy).toHaveBeenLastCalledWith(2, false);
    expect(store.snapshot.masterVolume).toBe(13);
    expect(store.snapshot.muted).toBe(true);
    expect(store.lastVolumeDeltaNotice?.delta).toBe(2);
    expect(store.lastVolumeDeltaNotice?.resultVolume).toBe(13);

    // 开启 unmuteOnUp=true 后，静音态下执行 +1 相对步进自动解除静音
    store.setVolumeUnmuteOnUp(true);
    expect(await store.stepMasterVolume(1)).toBe(true);
    expect(stepVolSpy).toHaveBeenLastCalledWith(1, true);
    expect(store.snapshot.masterVolume).toBe(14);
    expect(store.snapshot.muted).toBe(false);
    expect(store.lastVolumeDeltaNotice?.delta).toBe(1);
    expect(store.lastVolumeDeltaNotice?.resultVolume).toBe(14);

    // 3. 另一窗口修改模式后经 studio://storage-changed 反向同步
    peerStore.setVolumeControlMode('absolute');
    peerStore.setVolumeUnmuteOnUp(false);
    await new Promise((r) => setTimeout(r, 10));
    expect(store.volumeControlMode).toBe('absolute');
    expect(store.volumeUnmuteOnUp).toBe(false);

    // 4. switchPersistenceModes 跨窗 L2 存储持久化与 studio://storage-changed 自动同步
    expect(peerStore.getSwitchPersistenceMode('master_volume')).toBe('persistent');
    peerStore.setSwitchPersistenceMode('master_volume', 'temporary');
    await new Promise((r) => setTimeout(r, 10));
    expect(store.getSwitchPersistenceMode('master_volume')).toBe('temporary');

    store.setSwitchPersistenceMode('master_volume', 'persistent');
    store.setSwitchPersistenceMode('lr_balance', 'temporary');
    await new Promise((r) => setTimeout(r, 10));
    expect(peerStore.getSwitchPersistenceMode('master_volume')).toBe('persistent');
    expect(peerStore.getSwitchPersistenceMode('lr_balance')).toBe('temporary');

    // 新挂起的第三窗口（模拟托盘浮窗后启动）应自动从 SQLite console 命名空间恢复持久化模式
    const lateTrayStore = new DeviceStore({ transport, logs: new LogsStore() });
    await lateTrayStore.init();
    expect(lateTrayStore.getSwitchPersistenceMode('master_volume')).toBe('persistent');
    expect(lateTrayStore.getSwitchPersistenceMode('lr_balance')).toBe('temporary');
    expect(await lateTrayStore.commitMasterVolume(24)).toBe(true);
    expect(setVolSpy).toHaveBeenLastCalledWith(24, true);
    expect(transport.getPersistedMasterVolume()).toBe(24);

    // 5. endVolumeDrag() 在 persistent 模式下正常松手（pointerup）应落盘，pointercancel 仅临时冲刷
    lateTrayStore.beginVolumeDrag();
    lateTrayStore.previewMasterVolume(33);
    await lateTrayStore.endVolumeDrag();
    expect(setVolSpy).toHaveBeenLastCalledWith(33, true);
    expect(transport.getPersistedMasterVolume()).toBe(33);

    lateTrayStore.beginVolumeDrag();
    lateTrayStore.previewMasterVolume(39);
    await lateTrayStore.endVolumeDrag(undefined, { cancelled: true });
    expect(setVolSpy).toHaveBeenLastCalledWith(39, false);
    expect(transport.getPersistedMasterVolume()).toBe(33);

    lateTrayStore.destroy();
    peerStore.destroy();
    store.destroy();
  });

  it('inferInitialPlatformOs 仅在 Tauri 运行时同步识别平台，普通浏览器恒返 unknown', () => {
    // 普通浏览器 / Headless Chromium 恒返回 unknown，确保跨视图几何基线 0 px 偏移
    expect(
      inferInitialPlatformOs(
        { userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15' },
        false,
      ),
    ).toBe('unknown');

    // Tauri 桌面 macOS（userAgentData 与标准 userAgent，不依赖已弃用的 navigator.platform）
    expect(
      inferInitialPlatformOs(
        {
          userAgentData: { platform: 'macOS' },
          userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0)',
        },
        true,
      ),
    ).toBe('macos');
    expect(
      inferInitialPlatformOs(
        { userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15' },
        true,
      ),
    ).toBe('macos');

    // iOS / Android 不得被误判为桌面 macOS 或 Linux
    expect(
      inferInitialPlatformOs(
        {
          userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)',
        },
        true,
      ),
    ).toBe('unknown');
    expect(inferInitialPlatformOs({ userAgent: 'Mozilla/5.0 (Linux; Android 15)' }, true)).toBe(
      'unknown',
    );

    // Tauri Windows / Linux 桌面识别
    expect(
      inferInitialPlatformOs({ userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64)' }, true),
    ).toBe('windows');
    expect(inferInitialPlatformOs({ userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' }, true)).toBe(
      'linux',
    );

    // 默认非 Tauri 环境下离线壳保持 unknown
    expect(createDisconnectedSnapshot().platform.os).toBe('unknown');
  });

  it('deviceStore.hydrated 在首份快照成功或失败结束后置为 true，中途销毁保持 false', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    expect(store.hydrated).toBe(false);
    expect(store.loading).toBe(true);

    await store.init();
    expect(store.hydrated).toBe(true);
    expect(store.loading).toBe(false);
    store.destroy();

    // 首拉失败也必须解除首帧门控，避免离线引导永久被吞
    const baseFail = new MockStudioTransport('V2Full');
    const failingTransport = delegateTransport(baseFail, {
      getStudioSnapshot: async () => {
        throw new Error('backend offline');
      },
    });
    const failStore = new DeviceStore({ transport: failingTransport, logs: new LogsStore() });
    expect(failStore.hydrated).toBe(false);
    await failStore.init();
    expect(failStore.hydrated).toBe(true);
    expect(failStore.loading).toBe(false);
    failStore.destroy();

    // init 在 getStudioSnapshot 挂起期间被销毁时不得误置 hydrated
    let resolveSnap!: (snap: StudioSnapshotDto) => void;
    let markSnapCalled!: () => void;
    const snapCalled = new Promise<void>((resolve) => {
      markSnapCalled = resolve;
    });
    const baseSlow = new MockStudioTransport('V2Full');
    const slowTransport = delegateTransport(baseSlow, {
      getStudioSnapshot: () =>
        new Promise<StudioSnapshotDto>((resolve) => {
          resolveSnap = resolve;
          markSnapCalled();
        }),
    });
    const abortedStore = new DeviceStore({ transport: slowTransport, logs: new LogsStore() });
    const pending = abortedStore.init();
    await snapCalled;
    abortedStore.destroy();
    resolveSnap(createMockSnapshot('V2Full'));
    await pending;
    expect(abortedStore.hydrated).toBe(false);
  });

  it('社区评论匿名可读、未登录发评透传结构化错误、登录后发评同步递增全部列表计数', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();
    await store.refreshCommunityAll();

    const target = store.communityPresets.find((p) => p.id === 'hub-vdsf-nearfield');
    expect(target).toBeDefined();
    if (!target) return;
    const initialCount = target.commentsCount;

    // 1. 匿名拉取评论列表
    const initialComments = await store.loadCommunityComments(target.id);
    expect(initialComments.length).toBeGreaterThanOrEqual(2);
    expect(initialComments[0]?.peqConfigId).toBe(target.id);

    // 2. 未登录发评必须拒绝并原样抛出结构化 CommandError
    await expect(store.postCommunityComment(target.id, '未登录测试')).rejects.toMatchObject({
      code: 'INVALID_ARGS',
      details: { reason: 'community_auth_required', scope: 'community' },
    });
    expect(store.communityCommentsError?.details?.reason).toBe('community_auth_required');

    // 3. 登录并收藏该预设，确保收藏列表与主列表同步递增 commentsCount
    const signedIn = await store.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'listener@example.com',
      secret: 'DemoPass123',
    });
    expect(signedIn).toBe(true);
    await store.toggleCommunityFavorite(target.id);
    await store.refreshFavoriteCommunityPresets();

    const posted = await store.postCommunityComment(target.id, '桌面 60cm 试听结像非常稳');
    expect(posted.peqConfigId).toBe(target.id);
    expect(posted.content).toBe('桌面 60cm 试听结像非常稳');
    expect(store.communityCommentsError).toBeNull();

    const updatedMain = store.communityPresets.find((p) => p.id === target.id);
    const updatedFav = store.favoriteCommunityPresets.find((p) => p.id === target.id);
    expect(updatedMain?.commentsCount).toBe(initialCount + 1);
    expect(updatedFav?.commentsCount).toBe(initialCount + 1);

    // 4. 再次拉取评论列表包含新发表的评论
    const reloaded = await store.loadCommunityComments(target.id);
    expect(reloaded.some((c) => c.id === posted.id && c.content === posted.content)).toBe(true);

    store.destroy();
  });

  it('200 ms 首跳意图防抖合并连点为单次 IPC、同源短路零 IPC、且在途改选走 120 ms 尾防抖 latest-wins', async () => {
    vi.useFakeTimers();
    try {
      const base = new MockStudioTransport('V2Full');
      const dispatched: string[] = [];
      const resolvers: Array<() => void> = [];

      const slowInputTransport = delegateTransport(base, {
        setInputSource: (src) => {
          dispatched.push(src);
          return new Promise<StudioSnapshotDto>((resolve) => {
            resolvers.push(() => {
              void base.setInputSource(src).then(resolve);
            });
          });
        },
      });

      const store = new DeviceStore({ transport: slowInputTransport, logs: new LogsStore() });
      await store.init();
      const initialSource = store.snapshot.inputSource;

      // 1. 同源点击直接短路，零 IPC、零延迟
      await store.setInputSource(initialSource);
      expect(dispatched).toEqual([]);
      expect(store.inputSwitchBusy).toBe(false);

      // 2. 200 ms 意图合并窗口内连点 Aux -> Optical -> Coax，立即乐观高亮最新目标且合并为单次 Coax IPC
      const p1 = store.setInputSource('Aux');
      expect(store.inputSwitchBusy).toBe(true);
      expect(store.displayedInputSource).toBe('Aux');
      expect(dispatched).toEqual([]);

      await vi.advanceTimersByTimeAsync(80);
      const p2 = store.setInputSource('Optical');
      expect(store.displayedInputSource).toBe('Optical');
      expect(dispatched).toEqual([]);

      await vi.advanceTimersByTimeAsync(80);
      const p3 = store.setInputSource('Coax');
      expect(store.displayedInputSource).toBe('Coax');
      expect(dispatched).toEqual([]);

      // 满 199 ms 仍不派发，满 200 ms 静止窗口后仅发出 1 次 Coax IPC（跳过中间 Aux/Optical）
      await vi.advanceTimersByTimeAsync(199);
      expect(dispatched).toEqual([]);
      await vi.advanceTimersByTimeAsync(1);
      expect(dispatched).toEqual(['Coax']);
      expect(store.inputSwitchBusy).toBe(true);

      // 3. 在途期间改选 Aux -> Usb：首跳完成后等待 120 ms 尾防抖，期间再次改选 Optical 则跳过 Usb
      const p4 = store.setInputSource('Aux');
      const p5 = store.setInputSource('Usb');
      expect(store.displayedInputSource).toBe('Usb');
      expect(dispatched).toEqual(['Coax']);

      resolvers.shift()?.();
      for (let i = 0; i < 6; i++) {
        await Promise.resolve();
      }
      // 刚完成时处于 120 ms 尾防抖窗口，不立即派发中间目标 Usb
      expect(dispatched).toEqual(['Coax']);
      expect(store.inputSwitchBusy).toBe(true);

      await vi.advanceTimersByTimeAsync(60);
      const p6 = store.setInputSource('Optical');
      expect(store.displayedInputSource).toBe('Optical');
      expect(dispatched).toEqual(['Coax']);

      // 尾防抖定时器被重置，再过 119 ms 仍未派发，满 120 ms 后跳过 Usb 直接发 Optical
      await vi.advanceTimersByTimeAsync(119);
      expect(dispatched).toEqual(['Coax']);
      await vi.advanceTimersByTimeAsync(1);
      expect(dispatched).toEqual(['Coax', 'Optical']);
      expect(store.inputSwitchBusy).toBe(true);

      resolvers.shift()?.();
      await Promise.all([p1, p2, p3, p4, p5, p6]);

      expect(dispatched).toEqual(['Coax', 'Optical']);
      expect(store.inputSwitchBusy).toBe(false);
      expect(store.pendingInputSource).toBeNull();
      expect(store.snapshot.inputSource).toBe('Optical');
      expect(store.displayedInputSource).toBe('Optical');

      // 4. 200 ms 内点击 Aux 后折返回当前源 Optical，直接短路取消定时器且零新增 IPC
      const p7 = store.setInputSource('Aux');
      expect(store.displayedInputSource).toBe('Aux');
      await vi.advanceTimersByTimeAsync(120);
      await store.setInputSource('Optical');
      await p7;
      await vi.advanceTimersByTimeAsync(250);
      expect(dispatched).toEqual(['Coax', 'Optical']);
      expect(store.inputSwitchBusy).toBe(false);
      expect(store.pendingInputSource).toBeNull();
      store.destroy();
    } finally {
      vi.useRealTimers();
    }
  });

  it('切源失败时清空 pendingInputSource，豁免 ble_timeout/switch_handoff_pending 盲刷新，真实断连触发单次防抖快照刷新', async () => {
    vi.useFakeTimers();
    try {
      const base = new MockStudioTransport('V2Full');
      let refreshCount = 0;
      let failReason: 'ble_timeout' | 'switch_handoff_pending' | 'transport_io' = 'ble_timeout';
      const disconnectedSnap = createDisconnectedSnapshot();
      disconnectedSnap.revision = 99;

      const failingTransport = delegateTransport(base, {
        getStudioSnapshot: async () => {
          refreshCount += 1;
          if (refreshCount === 1) {
            return base.getStudioSnapshot();
          }
          return disconnectedSnap;
        },
        setInputSource: async () => {
          throw {
            code: 'TRANSPORT_IO',
            message:
              failReason === 'ble_timeout'
                ? 'BLE response timed out during switch'
                : failReason === 'switch_handoff_pending'
                  ? 'Input switch handoff pending'
                  : 'BLE link disconnected',
            recoverable: true,
            details: { reason: failReason },
          };
        },
      });

      const toast = new ToastStore();
      const store = new DeviceStore({ transport: failingTransport, logs: new LogsStore(), toast });
      await store.init();
      expect(store.isOnline).toBe(true);
      expect(refreshCount).toBe(1);

      // 1. 单次 ble_timeout 且仍在线：豁免 150 ms 盲刷新，不把健康连接闪断
      const pTimeout = store.setInputSource('Aux');
      await vi.advanceTimersByTimeAsync(200);
      await pTimeout;
      expect(store.pendingInputSource).toBeNull();
      expect(store.inputSwitchBusy).toBe(false);
      expect(store.lastError?.details?.reason).toBe('ble_timeout');

      await vi.advanceTimersByTimeAsync(300);
      expect(refreshCount).toBe(1);
      expect(store.isOnline).toBe(true);

      // 2. switch_handoff_pending：抑制红错 Toast、不污染 lastError、且不触发 150 ms 盲刷新
      store.clearError();
      toast.clear();
      failReason = 'switch_handoff_pending';
      const pHandoff = store.setInputSource('Coax');
      await vi.advanceTimersByTimeAsync(200);
      await pHandoff;
      expect(store.pendingInputSource).toBeNull();
      expect(store.inputSwitchBusy).toBe(false);
      expect(store.lastError).toBeNull();
      expect(toast.items).toHaveLength(0);

      await vi.advanceTimersByTimeAsync(300);
      expect(refreshCount).toBe(1);
      expect(store.isOnline).toBe(true);

      // 3. 真实 transport_io 断连：触发单次 150 ms 防抖刷新并脱离僵尸态
      failReason = 'transport_io';
      const pDisconnect = store.setInputSource('Optical');
      await vi.advanceTimersByTimeAsync(200);
      await pDisconnect;
      expect(store.pendingInputSource).toBeNull();
      expect(store.inputSwitchBusy).toBe(false);
      expect(store.lastError?.code).toBe('TRANSPORT_IO');

      await vi.advanceTimersByTimeAsync(200);
      expect(refreshCount).toBe(2);
      expect(store.isOnline).toBe(false);
      store.destroy();
    } finally {
      vi.useRealTimers();
    }
  });

  it('纯 BLE v2-full 切至 USB DAC 且未开启保活时展示自动开启 USB 保活 BLE 提示', async () => {
    const base = new MockStudioTransport('V2Full');
    const bleSnap = createMockSnapshot('V2Full');
    bleSnap.canControlOffTimer = false;
    bleSnap.transportMode = 'ble_gaia';
    bleSnap.inputSource = 'Bluetooth';
    bleSnap.bootConfig = {
      ...bleSnap.bootConfig,
      v2_flags: bleSnap.bootConfig.v2_flags & ~V2_FLAG_USB_KEEPALIVE,
    };

    const bleTransport = delegateTransport(base, {
      getStudioSnapshot: async () => structuredClone(bleSnap),
      setInputSource: async (src) => ({
        ...structuredClone(bleSnap),
        revision: bleSnap.revision + 1,
        inputSource: src,
        bootConfig: {
          ...bleSnap.bootConfig,
          v2_flags:
            src === 'Usb'
              ? bleSnap.bootConfig.v2_flags | V2_FLAG_USB_KEEPALIVE
              : bleSnap.bootConfig.v2_flags,
        },
      }),
    });

    const toast = new ToastStore();
    const store = new DeviceStore({ transport: bleTransport, logs: new LogsStore(), toast });
    await store.init();
    expect(store.isPureBleConnection).toBe(true);
    expect(store.snapshot.bootConfig.v2_flags & V2_FLAG_USB_KEEPALIVE).toBe(0);

    await store.setInputSource('Usb');

    expect(store.snapshot.inputSource).toBe('Usb');
    expect(store.snapshot.bootConfig.v2_flags & V2_FLAG_USB_KEEPALIVE).not.toBe(0);
    expect(
      toast.items.some(
        (item) =>
          item.tone === 'info' &&
          item.content.kind === 'notice' &&
          item.content.notice.kind === 'usb_keep_ble_auto_enabled',
      ),
    ).toBe(true);
    toast.destroy();
    store.destroy();
  });

  it('注入 TRANSPORT_IO 硬件链路异常后收到新 revision 在线快照立即清除红灯恢复绿灯', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new DeviceStore({ transport, logs: new LogsStore() });
    await store.init();
    expect(store.hardwareError).toBeNull();

    store.reportError({
      code: 'TRANSPORT_IO',
      message: 'USB HID link dropped temporarily',
      recoverable: true,
      details: { reason: 'hid_not_connected' },
    });
    expect(store.hardwareError?.code).toBe('TRANSPORT_IO');

    // 收到新 revision 的 connected: true 快照（自动重连成功），硬件红灯必须立即清除
    const reconnectedSnap = structuredClone(store.snapshot);
    reconnectedSnap.revision += 1;
    reconnectedSnap.connected = true;
    expect(store.applySnapshot(reconnectedSnap)).toBe(true);
    expect(store.hardwareError).toBeNull();
    expect(store.lastError).toBeNull();

    // 非硬件链路错误（例如参数校验失败）不应被在线快照误清
    store.reportError({
      code: 'INVALID_ARGS',
      message: 'invalid gain',
      recoverable: true,
      details: { reason: 'peq_gain_out_of_range' },
    });
    expect(store.hardwareError).toBeNull();
    const nextOnlineSnap = structuredClone(reconnectedSnap);
    nextOnlineSnap.revision += 1;
    nextOnlineSnap.connected = true;
    expect(store.applySnapshot(nextOnlineSnap)).toBe(true);
    expect(store.lastError?.code).toBe('INVALID_ARGS');

    store.destroy();
  });

  it('OTA 活动阶段锁定全部硬件写能力标志并拦截跨窗 onNavigate 切离 firmware 页签', async () => {
    const transport = new MockStudioTransport('V2Full');
    const navBox: { cb?: (tab: string) => void } = {};
    const origSubscribe = transport.subscribeNavigate.bind(transport);
    transport.subscribeNavigate = async (cb) => {
      navBox.cb = cb as (tab: string) => void;
      return origSubscribe(cb);
    };

    const toast = new ToastStore();
    const store = new DeviceStore({ transport, logs: new LogsStore(), toast });
    await store.init();
    store.activeSection = 'firmware';

    for (const phase of ['handshaking', 'streaming', 'post_commit_hold'] as const) {
      const otaSnap = structuredClone(store.snapshot);
      otaSnap.revision += 1;
      otaSnap.connected = true;
      otaSnap.ota = {
        ...otaSnap.ota,
        phase,
        holdRemainingMs: phase === 'post_commit_hold' ? 4_000 : 0,
      };
      expect(store.applySnapshot(otaSnap)).toBe(true);
      expect(store.isOtaLocked).toBe(true);
      expect(store.canSwitchInput).toBe(false);
      expect(store.canControlMasterVolume).toBe(false);
      expect(store.canControlAutoSleep).toBe(false);
      expect(store.canControlOffTimer).toBe(false);
      expect(store.canControlLedRgb).toBe(false);
      expect(store.canControlLedBlackout).toBe(false);
      expect(store.canControlBtGameMode).toBe(false);
      expect(store.canControlBootConfig).toBe(false);
      expect(store.canControlBalanceAndMono).toBe(false);
      expect(store.canReverseLr).toBe(false);
      expect(store.canUseBtAdvanced).toBe(false);
      expect(store.canWritePeqHardware).toBe(false);
      expect(store.canSwitchEqPreset).toBe(false);
      expect(store.canTogglePromptTone).toBe(false);
      expect(store.canToggleLdac).toBe(false);
      expect(store.canTriggerDangerPowerOff).toBe(false);
      expect(store.canUseUsbDebug).toBe(false);

      navBox.cb?.('console');
      expect(store.activeSection).toBe('firmware');
    }

    const doneSnap = structuredClone(store.snapshot);
    doneSnap.revision += 1;
    doneSnap.ota = { ...doneSnap.ota, phase: 'completed', holdRemainingMs: 0 };
    expect(store.applySnapshot(doneSnap)).toBe(true);
    expect(store.isOtaLocked).toBe(false);
    expect(store.canSwitchInput).toBe(true);

    navBox.cb?.('console');
    expect(store.activeSection).toBe('console');

    toast.destroy();
    store.destroy();
  });

  it('副窗被动水合透传 passive: true 且手动重试在未发现设备时诚实提示未找到而非已刷新', async () => {
    const base = new MockStudioTransport('V2Full');
    const calls: Array<{ passive?: boolean } | undefined> = [];
    const offlineSnap = {
      ...createDisconnectedSnapshot(),
      revision: 2,
      connected: false,
      connectionPhase: 'disconnected' as const,
    };
    const transport = delegateTransport(base, {
      getStudioSnapshot: async (options?: { passive?: boolean }) => {
        calls.push(options);
        return structuredClone(offlineSnap);
      },
    });
    const toast = new ToastStore();
    const store = new DeviceStore({ transport, logs: new LogsStore(), toast });

    await store.init({ passive: true });
    expect(calls[0]).toEqual({ passive: true });

    await store.refreshSnapshot();
    expect(calls[1]).toBeUndefined();
    expect(
      toast.items.some(
        (item) =>
          item.content.kind === 'notice' && item.content.notice.kind === 'connection_not_found',
      ),
    ).toBe(true);

    toast.destroy();
    store.destroy();
  });
});
