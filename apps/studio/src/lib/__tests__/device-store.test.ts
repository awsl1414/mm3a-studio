import { describe, expect, it, vi } from 'vitest';
import {
  BT_CODEC_CODES,
  COMMUNITY_PRESETS,
  SAMPLE_APO_TEXT,
  SAMPLE_ROOM_FR_CSV,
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
    setMasterVolume: (v) => base.setMasterVolume(v),
    stepMasterVolume: (d) => base.stepMasterVolume(d),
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
    setMultipointEnabled: (e) => base.setMultipointEnabled(e),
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
    fetchCommunityAvatar: (path) => base.fetchCommunityAvatar(path),
    fetchOfficialFrCatalog: () => base.fetchOfficialFrCatalog(),
    fetchReferenceCurvePoints: (path) => base.fetchReferenceCurvePoints(path),
    publishCommunityPreset: (req) => base.publishCommunityPreset(req),
    pickFotFile: (t) => base.pickFotFile(t),
    buildOfflinePatchFot: (req) => base.buildOfflinePatchFot(req),
    inspectFotFile: (p) => base.inspectFotFile(p),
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

    // 超过 8 段必须拒绝（绝不静默截断）
    const nineBands = Array.from(
      { length: 9 },
      (_, i) => `Filter ${i + 1}: ON PK Fc ${100 * (i + 1)} Hz Gain -1.0 dB Q 1.0`,
    ).join('\n');
    const rejected = await store.importApoText(nineBands);
    expect(rejected).toBeNull();
    expect(store.lastError?.code).toBe('INVALID_ARGS');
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

  it('ToastStore 严守最多 2 条上限、分级自动消失与 hover/focus 暂停恢复倒计时', () => {
    vi.useFakeTimers();
    try {
      const toast = new ToastStore();

      const id1 = toast.pushNotice({ kind: 'snapshot_refreshed' });
      const id2 = toast.pushNotice({ kind: 'input_switched', input: 'Usb' });
      expect(toast.items).toHaveLength(2);

      // 第 3 条入队时必须淘汰最旧第 1 条，始终不超过 2 条
      const id3 = toast.pushSecretQuote(2);
      expect(toast.items).toHaveLength(2);
      expect(toast.items.map((item) => item.id)).toEqual([id2, id3]);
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

    // P0-1：toggleCommunityFavorite 仅原地合并 favorited/favoritesCount，绝不抹除原有预设元数据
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

    // P1-3：传入 overridePayload 时使用工作台草稿而非旧硬件快照，且强制钳位正值 preGainDb <= 0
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

    // P0-2：deleteCommunityPreset 返回 void（undefined）时，deleteMyCommunityPreset 返回 true 并更新本地状态
    if (published) {
      const deleted = await store.deleteMyCommunityPreset(published.id);
      expect(deleted).toBe(true);
      expect(deleteSpy).toHaveBeenCalledWith(published.id);
      expect(store.communityPresets.some((p) => p.id === published.id)).toBe(false);
      expect(store.communitySession.publishedCount).toBe(0);
    }

    // P1-4：按标签 title 或 uuid 选中均规范化为 tag.uuid 传给 listCommunityPresets({ tagId })
    const vdsfTag = store.communityTags.find((t) => t.title === 'VDSF');
    expect(vdsfTag).toBeDefined();
    if (vdsfTag) {
      store.setCommunityTag(vdsfTag.title);
      expect(store.communitySelectedTag).toBe(vdsfTag.uuid);
      await store.searchCommunityPresets();
      expect(listSpy).toHaveBeenLastCalledWith({ query: null, tagId: vdsfTag.uuid });
      expect(store.sortedCommunityPresets.length).toBeGreaterThan(0);
      expect(
        store.sortedCommunityPresets.every(
          (p) => p.tag === vdsfTag.title || p.tags.includes(vdsfTag.title),
        ),
      ).toBe(true);
    }

    store.destroy();
  });

  it('相对音量步进（-2/-1/+1/+2）与静音翻转在 V2Full 正确钳位，在 Stock125 触发 ADR-002 锁止', async () => {
    const fullTransport = new MockStudioTransport('V2Full');
    const fullStore = new DeviceStore({ transport: fullTransport, logs: new LogsStore() });
    await fullStore.init();

    const startVol = fullStore.snapshot.masterVolume;
    expect(await fullStore.stepMasterVolume(2)).toBe(true);
    expect(fullStore.snapshot.masterVolume).toBe(Math.min(16, startVol + 2));

    expect(await fullStore.stepMasterVolume(-1)).toBe(true);
    expect(fullStore.snapshot.masterVolume).toBe(Math.min(16, startVol + 2) - 1);

    // 连续步进到上限 16 不越界
    expect(await fullStore.setMasterVolume(15)).toBe(true);
    expect(await fullStore.stepMasterVolume(2)).toBe(true);
    expect(fullStore.snapshot.masterVolume).toBe(16);

    // 连续步进到下限 0 不越界
    expect(await fullStore.setMasterVolume(1)).toBe(true);
    expect(await fullStore.stepMasterVolume(-2)).toBe(true);
    expect(fullStore.snapshot.masterVolume).toBe(0);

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
});
