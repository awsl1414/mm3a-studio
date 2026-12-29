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
    getStudioSnapshot: () => base.getStudioSnapshot(),
    setInputSource: (s) => base.setInputSource(s),
    setMasterVolume: (v) => base.setMasterVolume(v),
    setMute: (m) => base.setMute(m),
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
    hideTrayWindow: () => base.hideTrayWindow(),
    solveAutoEq: (req) => base.solveAutoEq(req),
    importApoText: (text) => base.importApoText(text),
    exportApoText: (bands, pg) => base.exportApoText(bands, pg),
    getCommunitySession: () => base.getCommunitySession(),
    loginCommunity: (req) => base.loginCommunity(req),
    logoutCommunity: () => base.logoutCommunity(),
    listCommunityPresets: (q) => base.listCommunityPresets(q),
    toggleCommunityLike: (id) => base.toggleCommunityLike(id),
    publishCommunityPreset: (req) => base.publishCommunityPreset(req),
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

  it('原厂 1.2.5 轨道下硬锁止高频主音量且绝不吞掉底层错误', async () => {
    const transport = new MockStudioTransport('Stock125');
    const setVolSpy = vi.spyOn(transport, 'setMasterVolume');
    const logs = new LogsStore();
    const store = new DeviceStore({ transport, logs });
    await store.init();

    expect(store.flashWearOnPreGain).toBe(true);
    expect(store.canControlMasterVolume).toBe(false);

    await store.setMasterVolume(10);
    expect(setVolSpy).not.toHaveBeenCalled();
    expect(store.lastError?.code).toBe('FLASH_PROTECTION_BLOCKED');

    // 不支持的能力（切源）也必须暴露 UNSUPPORTED_CAPABILITY 而非静默吞错
    await store.setInputSource('Optical');
    expect(store.lastError?.code).toBe('UNSUPPORTED_CAPABILITY');
    expect(logs.entries.some((e) => e.level === 'WARN')).toBe(true);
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
});
