import { afterEach, describe, expect, it, vi } from 'vitest';
import { FOT_CONSTANTS } from '../constants';
import { enUS, zhCN } from '../i18n';
import {
  formatOtaCompletedBanner,
  formatOtaDetectedProfileLabel,
  formatOtaFirmwareSafetyStep,
  formatOtaPreparedSourceLabel,
  formatOtaSafetySteps,
  formatOtaStatusNotice,
  formatOtaTargetDisplayLabel,
} from '../i18n/ota-formatter';
import { MockStudioTransport } from '../mock-transport';
import {
  buildOtaLinkKey,
  classifyOtaTransportMode,
  isFirmwareVersionGreater,
  OTA_SAFETY_STEP_COUNT,
  OtaStore,
  precheckFotBuffer,
} from '../stores/ota.svelte';
import type { FirmwareTrack, OtaPreflightDto, PreparedOfficialFirmwareDto } from '../types';

function makeValidFotBuffer(): ArrayBuffer {
  const buf = new ArrayBuffer(FOT_CONSTANTS.EXPECTED_SIZE);
  const bytes = new Uint8Array(buf);
  FOT_CONSTANTS.MAGIC_BYTES.forEach((b, idx) => {
    bytes[idx] = b;
  });
  const view = new DataView(buf);
  view.setUint32(FOT_CONSTANTS.ROM_PRODUCT_ID_OFFSET, FOT_CONSTANTS.ROM_PRODUCT_ID, true);
  return buf;
}

describe('OtaStore BLE FF15 安全清单与 .fot 门禁', () => {
  it('5 项安全确认项默认全部未勾选且双语文案均不含 USB-C 有线刷机误导', () => {
    const store = new OtaStore();
    expect(store.checklist).toHaveLength(OTA_SAFETY_STEP_COUNT);
    expect(store.checklist.every((item) => item === false)).toBe(true);
    expect(store.checkedCount).toBe(0);
    expect(store.canStartFlash).toBe(false);

    const zhJoined = zhCN.firmware.step2.safetySteps.join(' ');
    expect(zhJoined).toContain('无线蓝牙');
    expect(zhJoined).toContain('拔除');
    expect(zhJoined).toMatch(/至少\s*5\s*秒/);
    expect(zhJoined).not.toContain('USB-C 数据线直连');

    const enJoined = enUS.firmware.step2.safetySteps.join(' ');
    expect(enJoined.toLowerCase()).toContain('wireless bluetooth');
    expect(enJoined.toLowerCase()).toContain('unplugged');
    expect(enJoined).toMatch(/>=\s*5\s*seconds/);
  });

  it('拦截高通误标 1.2.2 固件（E-10）、错误大小、错误魔数与错误 ROM Product ID 并返回结构化错误码', () => {
    const fake122 = new ArrayBuffer(FOT_CONSTANTS.QUALCOMM_122_SIZE);
    const fakeBytes = new Uint8Array(fake122);
    for (let i = 0; i < FOT_CONSTANTS.QUALCOMM_MAGIC.length; i++) {
      fakeBytes[i] = FOT_CONSTANTS.QUALCOMM_MAGIC.charCodeAt(i);
    }
    const res122 = precheckFotBuffer('MM3A-1.2.2.bin', fake122);
    expect(res122.valid).toBe(false);
    expect(res122.errorCode).toBe('mislabeled_qualcomm_e10');

    const badSize = precheckFotBuffer('short.fot', new ArrayBuffer(1_024));
    expect(badSize.valid).toBe(false);
    expect(badSize.errorCode).toBe('invalid_size');

    const badMagic = new ArrayBuffer(FOT_CONSTANTS.EXPECTED_SIZE);
    const badMagicRes = precheckFotBuffer('bad-magic.fot', badMagic);
    expect(badMagicRes.valid).toBe(false);
    expect(badMagicRes.errorCode).toBe('invalid_magic');

    const badPidBuf = makeValidFotBuffer();
    new DataView(badPidBuf).setUint32(FOT_CONSTANTS.ROM_PRODUCT_ID_OFFSET, 0xdeadbeef, true);
    const badPid = precheckFotBuffer('wrong-pid.fot', badPidBuf);
    expect(badPid.valid).toBe(false);
    expect(badPid.errorCode).toBe('invalid_product_id');
    expect(badPid.actualProductId).toBe('0xDEADBEEF');
  });

  it('仅当加载合法 .fot、预检通过且全部 5 项均手动勾选后才允许触发刷机', async () => {
    const transport = new MockStudioTransport('Stock125');
    const store = new OtaStore();
    store.inspectFotBytes('MM3A-1.2.5-v2-full.fot', makeValidFotBuffer());
    expect(store.fotValidated).toBe(true);
    expect(store.statusNotice?.kind).toBe('fot_valid');
    expect(store.canStartFlash).toBe(false);

    for (let i = 0; i < 4; i++) {
      store.toggleStep(i);
    }
    expect(store.allChecked).toBe(false);
    expect(store.canStartFlash).toBe(false);

    store.toggleStep(4);
    expect(store.allChecked).toBe(true);
    // 预检尚未通过前必须继续锁定刷机门禁（P0-3 双端统一）
    expect(store.canStartFlash).toBe(false);

    const preflight = await store.runPreflight(transport);
    expect(preflight?.ready).toBe(true);
    expect(store.canStartFlash).toBe(true);

    store.toggleStep(1);
    expect(store.canStartFlash).toBe(false);
    store.destroy();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('支持离线补丁构建（含 XRES 静音包）、E-10 误标拦截、回滚原厂 1.2.5 与 90 8B FF 后 >= 5 秒强保连倒计时', async () => {
    vi.useFakeTimers();
    const transport = new MockStudioTransport('Stock125');
    const store = new OtaStore();

    // 离线构建拦截 1.2.2 误标镜像
    const badBuild = await store.buildOfflinePatch(
      transport,
      'v2-full',
      '/downloads/MM3A-1.2.2.bin',
      true,
    );
    expect(badBuild).toBeNull();
    expect(store.lastError?.code).toBe('FOT_VALIDATION_FAILED');
    expect(store.lastError?.details?.reason).toBe('mislabeled_qualcomm_e10');

    // 合法原厂基线构建 v2-full + XRES 静音包
    const built = await store.buildOfflinePatch(
      transport,
      'v2-full',
      '/firmware/MM3A-1.2.5.fot',
      true,
    );
    expect(built).not.toBeNull();
    expect(built?.sizeBytes).toBe(FOT_CONSTANTS.EXPECTED_SIZE);
    expect(built?.xresSilentPack).toBe(true);
    expect(store.fotValidated).toBe(true);
    expect(store.canStartFlash).toBe(false); // 5 项默认未勾选，仍锁死

    // 运行预检
    const preflight = await store.runPreflight(transport);
    expect(preflight?.ready).toBe(true);

    // 勾选全部 5 项后启动 BLE FF15 刷机，进入不可中断的 >= 5 秒保连倒计时
    for (let i = 0; i < OTA_SAFETY_STEP_COUNT; i++) {
      store.toggleStep(i);
    }
    expect(store.canStartFlash).toBe(true);

    const status = await store.startBleFf15Ota(transport);
    expect(status).not.toBeNull();
    expect(store.otaProgress.blocksSent).toBe(FOT_CONSTANTS.BLOCKS);
    expect(store.otaProgress.minPostCommitHoldMs).toBeGreaterThanOrEqual(
      FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
    );
    expect(store.isPostCommitHolding).toBe(true);
    expect(store.canStartFlash).toBe(false); // 保连期间禁止重复触发

    // 前进 3 秒，仍在保连守卫中
    vi.advanceTimersByTime(3_000);
    expect(store.isPostCommitHolding).toBe(true);
    expect(store.holdRemainingSec).toBeGreaterThanOrEqual(2);

    // 满 5 秒后但后端未推送 completed 前保持锁定等待终态（P0-2 防提前解锁）
    vi.advanceTimersByTime(2_500);
    expect(store.isPostCommitHolding).toBe(true);
    expect(store.otaProgress.phase).toBe('post_commit_hold');
    expect(store.otaProgress.holdRemainingMs).toBe(0);

    // 收到后端权威 completed 终态后才解锁
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.isPostCommitHolding).toBe(false);
    expect(store.otaProgress.phase).toBe('completed');
    expect(store.statusNotice?.kind).toBe('ota_completed');

    // 一键切换回滚原厂 1.2.5
    store.selectRollbackStock125();
    expect(store.selectedTarget).toBe('stock-1.2.5');
    expect(store.xresSilentPack).toBe(false);

    store.destroy();
  });

  it('OTA handshaking/streaming 期间锁定控件且绝不秒报 completed，终态立即停止保连计时且不反复重置 5 秒', async () => {
    vi.useFakeTimers();
    const base = new MockStudioTransport('Stock125');
    const store = new OtaStore();
    store.inspectFotBytes('MM3A-1.2.5-v2-full.fot', makeValidFotBuffer());
    await store.runPreflight(base);
    for (let i = 0; i < OTA_SAFETY_STEP_COUNT; i++) {
      store.toggleStep(i);
    }

    // 模拟真实桌面端 startBleFf15Ota 先返回 handshaking
    const startSpy = vi.spyOn(base, 'startBleFf15Ota').mockResolvedValueOnce({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });

    const status = await store.startBleFf15Ota(base);
    expect(startSpy).toHaveBeenCalledTimes(1);
    expect(status?.phase).toBe('handshaking');
    expect(store.isOtaActive).toBe(true);
    expect(store.canStartFlash).toBe(false);
    expect(store.statusNotice?.kind).toBe('ota_in_progress');

    // 刷机期间禁止更改目标或取消勾选清单
    store.selectTarget('v2-lite');
    expect(store.selectedTarget).toBe('v2-full');
    store.toggleStep(0);
    expect(store.checklist[0]).toBe(true);

    // 进入 streaming 阶段
    store.syncOtaStatus({
      phase: 'streaming',
      blocksSent: 837,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.isOtaActive).toBe(true);
    expect(store.progressPercent).toBe(50);
    expect(store.statusNotice?.kind).toBe('ota_in_progress');

    // 进入 post_commit_hold（5000ms）
    store.syncOtaStatus({
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 5_000,
      lastError: null,
    });
    vi.advanceTimersByTime(3_000);
    expect(store.holdRemainingSec).toBeLessThanOrEqual(2);

    // 后端重发相同 5000ms 快照时，绝不把本地倒计时重置回 5 秒！
    store.syncOtaStatus({
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 5_000,
      lastError: null,
    });
    expect(store.holdRemainingSec).toBeLessThanOrEqual(2);

    // 若后端提前报告 failed，必须立即停止本地定时器，后续推进时间绝不翻转为 completed
    store.syncOtaStatus({
      phase: 'failed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: 'BLE link dropped unexpectedly',
    });
    expect(store.isPostCommitHolding).toBe(false);
    expect(store.isOtaActive).toBe(false);
    expect(store.otaProgress.phase).toBe('failed');
    expect(store.statusNotice?.kind).toBe('ota_failed');

    vi.advanceTimersByTime(6_000);
    expect(store.otaProgress.phase).toBe('failed');
    store.destroy();
  });

  it('v2-lite 全链路：离线构建、USB-C 未拔预检拦截、拔线后刷入 >=5s 保连与原厂 1.2.5 档位错配/回滚校验', async () => {
    vi.useFakeTimers();
    const transport = new MockStudioTransport('Stock125');
    const store = new OtaStore();

    // 1. 构建 v2-lite 离线补丁
    const built = await store.buildOfflinePatch(
      transport,
      'v2-lite',
      '/firmware/MM3A-1.2.5.fot',
      false,
    );
    expect(built).not.toBeNull();
    expect(built?.detectedProfile).toBe('v2-lite');
    expect(store.selectedTarget).toBe('v2-lite');

    // 2. USB-C 仍处于连接态时，预检与刷机必须双双阻断
    const snapWithUsb = await transport.getStudioSnapshot();
    snapWithUsb.transportMode = 'usb+ble';
    const usbTransport = new MockStudioTransport('Stock125');
    Object.assign(usbTransport as unknown as { state: typeof snapWithUsb }, {
      state: snapWithUsb,
    });
    const blockedPreflight = await store.runPreflight(usbTransport);
    expect(blockedPreflight?.ready).toBe(false);
    expect(blockedPreflight?.usbDisconnected).toBe(false);
    expect(blockedPreflight?.blockingReason).toBe('usb_still_connected');
    expect(store.statusNotice).toEqual({
      kind: 'preflight_blocked',
      reason: 'usb_still_connected',
    });

    for (let i = 0; i < OTA_SAFETY_STEP_COUNT; i++) {
      store.toggleStep(i);
    }
    const blockedStart = await store.startBleFf15Ota(usbTransport);
    expect(blockedStart).toBeNull();
    expect(store.lastError?.code).toBe('OTA_PREFLIGHT_FAILED');
    expect(store.lastError?.details?.reason).toBe('usb_still_connected');

    // 3. 拔除 USB-C 后预检通过，执行 v2-lite 刷入并走完 >= 5 秒保连
    const okPreflight = await store.runPreflight(transport);
    expect(okPreflight?.ready).toBe(true);
    const flashStatus = await store.startBleFf15Ota(transport);
    expect(flashStatus?.phase).toBe('post_commit_hold');
    expect(store.isPostCommitHolding).toBe(true);
    vi.advanceTimersByTime(5_500);
    expect(store.otaProgress.phase).toBe('post_commit_hold');
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.otaProgress.phase).toBe('completed');
    expect((await transport.getStudioSnapshot()).firmwareTrack).toBe('V2Lite');

    // 4. 切换回滚官方 1.2.5 时，若未替换掉 v2-lite.fot，必须以 ota_target_profile_mismatch 拦截
    store.selectRollbackStock125();
    expect(store.selectedTarget).toBe('stock-1.2.5');
    const mismatchStart = await store.startBleFf15Ota(transport);
    expect(mismatchStart).toBeNull();
    expect(store.lastError?.code).toBe('FOT_VALIDATION_FAILED');
    expect(store.lastError?.details?.reason).toBe('ota_target_profile_mismatch');
    expect(store.lastError?.details?.targetProfile).toBe('stock-1.2.5');
    expect(store.lastError?.details?.detectedProfile).toBe('v2-lite');

    // 5. 加载官方 MM3A-1.2.5.fot 后（离开完刷态会强制重置 01/02，且更换固件重置 04）成功回滚
    const inspectedStock = await store.inspectFotPath(transport, '/firmware/MM3A-1.2.5.fot');
    expect(inspectedStock?.detectedProfile).toBe('stock-1.2.5');
    expect(store.preparedSource).toBe('local_import');
    expect(store.checklist[0]).toBe(false);
    expect(store.checklist[1]).toBe(false);
    expect(store.checklist[3]).toBe(false);
    expect(store.canStartFlash).toBe(false);
    await store.runPreflight(transport);
    store.toggleStep(0);
    store.toggleStep(1);
    store.toggleStep(3);
    expect(store.canStartFlash).toBe(true);
    const rollbackStatus = await store.startBleFf15Ota(transport);
    expect(rollbackStatus?.phase).toBe('post_commit_hold');
    vi.advanceTimersByTime(5_500);
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.otaProgress.phase).toBe('completed');
    expect((await transport.getStudioSnapshot()).firmwareTrack).toBe('Stock125');

    store.destroy();
  });

  it('按刷前源轨道分流升级完成指引：原厂 1.2.5 首刷提示长按旋钮 2–3 秒开机，v2 轨道提示约 6 秒自动重启', async () => {
    vi.useFakeTimers();
    let currentTrack: FirmwareTrack = 'Stock125';
    const store = new OtaStore({
      getSourceTrack: () => currentTrack,
    });

    // 1. 从官方 1.2.5 首刷 v2-full：刷前锁定 sourceTrack='Stock125'，即便刷后设备已切为 V2Full 仍显示长按旋钮 2–3 秒指引
    const stockTransport = new MockStudioTransport('Stock125');
    await store.buildOfflinePatch(stockTransport, 'v2-full', '/firmware/MM3A-1.2.5.fot', false);
    await store.runPreflight(stockTransport);
    for (let i = 0; i < OTA_SAFETY_STEP_COUNT; i++) {
      store.toggleStep(i);
    }
    await store.startBleFf15Ota(stockTransport);
    expect(store.sourceTrack).toBe('Stock125');
    // 模拟设备重启后快照切到新轨道
    currentTrack = 'V2Full';
    vi.advanceTimersByTime(5_500);
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.otaProgress.phase).toBe('completed');
    const stockNotice = store.statusNotice;
    expect(stockNotice).toEqual({
      kind: 'ota_completed',
      target: 'v2-full',
      sourceTrack: 'Stock125',
    });

    const stockBannerZh = formatOtaCompletedBanner(store.sourceTrack, zhCN);
    const stockBannerEn = formatOtaCompletedBanner(store.sourceTrack, enUS);
    expect(stockBannerZh).toContain('长按音箱旋钮 2–3 秒');
    expect(stockBannerEn).toContain('2-3 seconds');
    if (stockNotice) {
      const stockNoticeZh = formatOtaStatusNotice(stockNotice, zhCN, (n) => String(n));
      expect(stockNoticeZh).toContain('2–3 秒');
    }

    // 2. 从已装 v2-full 回滚官方 1.2.5：刷前锁定 sourceTrack='V2Full'，完成后提示约 6 秒自动重启免按键
    const v2Transport = new MockStudioTransport('V2Full');
    store.selectRollbackStock125();
    expect(store.checklist[0]).toBe(false);
    expect(store.checklist[1]).toBe(false);
    await store.inspectFotPath(v2Transport, '/firmware/MM3A-1.2.5.fot');
    await store.runPreflight(v2Transport);
    expect(store.checklist[3]).toBe(false);
    store.toggleStep(0);
    store.toggleStep(1);
    store.toggleStep(3);
    await store.startBleFf15Ota(v2Transport);
    expect(store.sourceTrack).toBe('V2Full');
    vi.advanceTimersByTime(5_500);
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.otaProgress.phase).toBe('completed');
    const v2Notice = store.statusNotice;
    expect(v2Notice).toEqual({
      kind: 'ota_completed',
      target: 'stock-1.2.5',
      sourceTrack: 'V2Full',
    });

    const v2BannerZh = formatOtaCompletedBanner(store.sourceTrack, zhCN);
    const v2BannerEn = formatOtaCompletedBanner(store.sourceTrack, enUS);
    expect(v2BannerZh).toContain('6 秒');
    expect(v2BannerZh).toContain('无需按键');
    expect(v2BannerEn).toContain('6 seconds');
    if (v2Notice) {
      const v2NoticeZh = formatOtaStatusNotice(v2Notice, zhCN, (n) => String(n));
      expect(v2NoticeZh).toContain('6 秒');
    }

    // 3. 源轨道未知时安全回退通用完成文案
    expect(formatOtaCompletedBanner(null, zhCN)).toBe(zhCN.firmware.progress.completedBanner);
    expect(formatOtaCompletedBanner(null, enUS)).toBe(enUS.firmware.progress.completedBanner);

    store.destroy();
  });

  it('支持一键自动下载缓存官方固件、强制重下、新版提示与并发竞态保护（LatestRequestGate）', async () => {
    expect(isFirmwareVersionGreater('1.2.6', '1.2.5')).toBe(true);
    expect(isFirmwareVersionGreater('v1.3', '1.2.5')).toBe(true);
    expect(isFirmwareVersionGreater('1.2.5', '1.2.5')).toBe(false);
    expect(isFirmwareVersionGreater('1.2.4', '1.2.5')).toBe(false);
    expect(isFirmwareVersionGreater('unknown', '1.2.5')).toBe(false);

    const transport = new MockStudioTransport('Stock125');
    const store = new OtaStore();
    store.attachTransport(transport);

    const initialStatus = await store.refreshOfficialCacheStatus();
    expect(initialStatus?.hasCachedBaseline).toBe(false);

    // 首次自动获取：fromCache=false，自动填充 inspectedPatch / fotCheck / baselineFotPath / preparedSource
    const first = await store.prepareOfficialFirmware();
    expect(first?.fromCache).toBe(false);
    expect(store.fotValidated).toBe(true);
    expect(store.preparedSource).toBe('auto_download');
    expect(store.officialCacheStatus?.hasCachedBaseline).toBe(true);
    expect(store.statusNotice?.kind).toBe('official_prepared');
    if (store.statusNotice?.kind === 'official_prepared') {
      expect(store.statusNotice.fromCache).toBe(false);
      const zhMsg = formatOtaStatusNotice(store.statusNotice, zhCN, (n) => String(n));
      const enMsg = formatOtaStatusNotice(store.statusNotice, enUS, (n) => String(n));
      expect(zhMsg).toContain('官方源');
      expect(enMsg.toLowerCase()).toContain('downloaded');
    }

    // 第二次切到 v2-lite：命中本地缓存 fromCache=true
    store.selectTarget('v2-lite');
    const second = await store.prepareOfficialFirmware();
    expect(second?.fromCache).toBe(true);
    expect(store.preparedSource).toBe('auto_cache');
    expect(store.inspectedPatch?.detectedProfile).toBe('v2-lite');
    expect(store.statusNotice?.kind).toBe('official_prepared');
    if (store.statusNotice?.kind === 'official_prepared') {
      expect(store.statusNotice.fromCache).toBe(true);
      const zhMsg = formatOtaStatusNotice(store.statusNotice, zhCN, (n) => String(n));
      expect(zhMsg).toContain('本地缓存');
    }

    // forceRedownload 绕过缓存
    const forced = await store.prepareOfficialFirmware({ forceRedownload: true });
    expect(forced?.fromCache).toBe(false);
    expect(store.preparedSource).toBe('auto_download');

    // 失败路径不吞错
    transport.injectNextError('prepareOfficialFirmware', {
      code: 'FOT_VALIDATION_FAILED',
      message: '官方 1.2.5 基线校验不匹配，为保护音箱安全已暂停自动生成',
      recoverable: true,
      details: { reason: 'baseline_version_mismatch' },
    });
    const failed = await store.prepareOfficialFirmware();
    expect(failed).toBeNull();
    expect(store.lastError?.code).toBe('FOT_VALIDATION_FAILED');
    expect(store.lastError?.details?.reason).toBe('baseline_version_mismatch');

    // 切换离开 stock-1.2.5 时清除过期 rollback_selected 提示
    store.selectRollbackStock125();
    expect(store.statusNotice?.kind).toBe('rollback_selected');
    store.selectTarget('v2-full');
    expect(store.statusNotice).toBeNull();

    // 并发竞态保护：先发的慢响应不得覆盖后发的新响应
    let resolveSlow!: (value: PreparedOfficialFirmwareDto) => void;
    let resolveFast!: (value: PreparedOfficialFirmwareDto) => void;
    const slowPromise = new Promise<PreparedOfficialFirmwareDto>((r) => {
      resolveSlow = r;
    });
    const fastPromise = new Promise<PreparedOfficialFirmwareDto>((r) => {
      resolveFast = r;
    });
    const spy = vi
      .spyOn(transport, 'prepareOfficialFirmware')
      .mockReturnValueOnce(slowPromise)
      .mockReturnValueOnce(fastPromise);

    store.selectTarget('v2-lite');
    const p1 = store.prepareOfficialFirmware();
    store.selectTarget('v2-full');
    const p2 = store.prepareOfficialFirmware();
    expect(store.isPreparingOfficial).toBe(true);

    resolveFast({
      inspect: {
        path: '/mock/firmware/patched/MM3A-v2-full.fot',
        fileName: 'MM3A-v2-full.fot',
        sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        magicValid: true,
        bootTag: FOT_CONSTANTS.BOOT_TAG,
        romProductId: '0xC6A3A868',
        crcValid: true,
        sha256: 'abc',
        detectedProfile: 'v2-full',
        xresSilentPack: false,
        valid: true,
        rejectionReason: null,
      },
      fromCache: true,
      baselinePath: '/mock/firmware/official/MM3A-1.2.5.fot',
      baselineVersion: '1.2.5',
      latestOfficialVersion: '1.2.6',
      latestOfficialDesc: 'Newer official',
      hasNewerOfficialVersion: true,
    });
    await p2;
    expect(store.inspectedPatch?.detectedProfile).toBe('v2-full');
    expect(store.latestOfficialVersion).toBe('1.2.6');
    expect(store.hasNewerOfficialVersion).toBe(true);
    expect(store.isPreparingOfficial).toBe(false);

    resolveSlow({
      inspect: {
        path: '/mock/firmware/patched/MM3A-v2-lite.fot',
        fileName: 'MM3A-v2-lite.fot',
        sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
        magicValid: true,
        bootTag: FOT_CONSTANTS.BOOT_TAG,
        romProductId: '0xC6A3A868',
        crcValid: true,
        sha256: 'def',
        detectedProfile: 'v2-lite',
        xresSilentPack: false,
        valid: true,
        rejectionReason: null,
      },
      fromCache: false,
      baselinePath: '/mock/firmware/official/MM3A-1.2.5.fot',
      baselineVersion: '1.2.5',
      latestOfficialVersion: '1.2.5',
      latestOfficialDesc: null,
      hasNewerOfficialVersion: false,
    });
    await p1;
    expect(store.inspectedPatch?.detectedProfile).toBe('v2-full');
    expect(store.hasNewerOfficialVersion).toBe(true);
    expect(store.latestOfficialVersion).toBe('1.2.6');
    expect(spy).toHaveBeenCalledTimes(2);

    // 验证新文案无协议黑话外泄
    const forbiddenTerms = ['BLE FF15', 'GAIA', '0xC6A3A868', 'E-10', 'SHA-256', 'XRES', 'W108'];
    const combinedCopy = [
      ...Object.values(zhCN.firmware.autoFetch).map((v) =>
        typeof v === 'function' ? v('v2-full', '857,088') : typeof v === 'string' ? v : '',
      ),
      ...Object.values(zhCN.firmware.autoFetch.sourceLabels),
      ...Object.values(zhCN.firmware.step2.safetyStepFirmwareBySource),
      ...Object.values(enUS.firmware.autoFetch).map((v) =>
        typeof v === 'function' ? v('v2-full', '857,088') : typeof v === 'string' ? v : '',
      ),
      ...Object.values(enUS.firmware.autoFetch.sourceLabels),
      ...Object.values(enUS.firmware.step2.safetyStepFirmwareBySource),
    ].join(' ');
    for (const term of forbiddenTerms) {
      expect(combinedCopy).not.toContain(term);
    }

    store.destroy();
  });

  it('preparedSource 在四种准备来源间切换与清空时准确流转，且 Step 3 第 04 项与确认态实时同步', async () => {
    const transport = new MockStudioTransport('Stock125');
    const store = new OtaStore();
    store.attachTransport(transport);

    expect(store.preparedSource).toBeNull();
    expect(formatOtaPreparedSourceLabel(null, zhCN)).toBeNull();
    expect(formatOtaSafetySteps(null, zhCN)).toHaveLength(OTA_SAFETY_STEP_COUNT);
    expect(formatOtaSafetySteps(null, enUS)).toHaveLength(OTA_SAFETY_STEP_COUNT);
    expect(formatOtaFirmwareSafetyStep(null, zhCN)).toBe('已准备好目标固件并通过完整性校验');
    expect(formatOtaFirmwareSafetyStep(null, enUS)).toBe(
      'Target firmware is prepared and passed integrity verification',
    );

    // 1. 在线下载 -> auto_download
    await store.prepareOfficialFirmware();
    expect(store.preparedSource).toBe('auto_download');
    expect(formatOtaFirmwareSafetyStep(store.preparedSource, zhCN)).toBe(
      '已从官方源下载并准备好目标固件，且通过完整性校验',
    );
    expect(formatOtaFirmwareSafetyStep(store.preparedSource, enUS)).toBe(
      'Downloaded and prepared target firmware from official source with integrity verified',
    );
    expect(formatOtaPreparedSourceLabel(store.preparedSource, zhCN)).toBe('官方源下载');
    expect(formatOtaPreparedSourceLabel(store.preparedSource, enUS)).toBe('Official download');

    // 模拟用户运行预检并勾选全部 5 项安全确认
    await store.runPreflight();
    expect(store.preflight?.ready).toBe(true);
    for (let i = 0; i < OTA_SAFETY_STEP_COUNT; i++) {
      store.toggleStep(i);
    }
    expect(store.allChecked).toBe(true);

    // 2. 切换目标并命中缓存 -> auto_cache（重置预检与第 04 项勾选，保留其余 4 项）
    store.selectTarget('v2-lite');
    await store.prepareOfficialFirmware();
    expect(store.preparedSource).toBe('auto_cache');
    expect(store.preflight).toBeNull();
    expect(store.checklist[3]).toBe(false);
    expect(store.checklist[0]).toBe(true);
    expect(formatOtaFirmwareSafetyStep(store.preparedSource, zhCN)).toBe(
      '已使用本地缓存官方基线生成目标固件，并通过完整性校验',
    );
    expect(formatOtaFirmwareSafetyStep(store.preparedSource, enUS)).toBe(
      'Prepared target firmware from cached official baseline with integrity verified',
    );

    // 3. 导入本地字节流 -> local_import（再次勾选第 04 项后切换验证自动复位）
    store.toggleStep(3);
    store.inspectFotBytes('MM3A-1.2.5.fot', makeValidFotBuffer());
    expect(store.preparedSource).toBe('local_import');
    expect(store.checklist[3]).toBe(false);
    expect(formatOtaFirmwareSafetyStep(store.preparedSource, zhCN)).toBe(
      '已导入本地 .fot 固件并通过完整性校验',
    );
    expect(formatOtaFirmwareSafetyStep(store.preparedSource, enUS)).toBe(
      'Imported local .fot firmware with integrity verified',
    );

    // 4. 离线构建 -> local_build
    store.toggleStep(3);
    const built = await store.buildOfflinePatch('v2-full', '/firmware/MM3A-1.2.5.fot', false);
    expect(built).not.toBeNull();
    expect(store.preparedSource).toBe('local_build');
    expect(store.checklist[3]).toBe(false);
    expect(formatOtaFirmwareSafetyStep(store.preparedSource, zhCN)).toBe(
      '已完成本地离线构建目标固件并通过完整性校验',
    );
    expect(formatOtaFirmwareSafetyStep(store.preparedSource, enUS)).toBe(
      'Built target firmware offline with integrity verified',
    );

    // 5. inspectFotPath 失败时清理残留的有效状态与 preparedSource
    store.toggleStep(3);
    await store.runPreflight();
    expect(store.preflight?.ready).toBe(true);
    transport.injectNextError('inspectFotFile', {
      code: 'FOT_VALIDATION_FAILED',
      message: 'invalid file',
      recoverable: true,
      details: { reason: 'fot_io_error' },
    });
    const failedInspect = await store.inspectFotPath('/missing/bad.fot');
    expect(failedInspect).toBeNull();
    expect(store.fotValidated).toBe(false);
    expect(store.preparedSource).toBeNull();
    expect(store.preflight).toBeNull();
    expect(store.checklist[3]).toBe(false);

    // 6. clearFot 复位为 null 且保持文案一致
    store.inspectFotBytes('MM3A-1.2.5.fot', makeValidFotBuffer());
    expect(store.preparedSource).toBe('local_import');
    store.toggleStep(3);
    store.clearFot();
    expect(store.preparedSource).toBeNull();
    expect(store.checklist[3]).toBe(false);

    // 7. 验证关键双语汇总与回滚提示不再强假定本地 .fot
    expect(zhCN.firmware.profiles['stock-1.2.5'].summary).toContain('自动获取');
    expect(enUS.firmware.profiles['stock-1.2.5'].summary.toLowerCase()).toContain('auto-fetch');
    expect(zhCN.firmware.flow.rollbackBuildHint).toContain('自动获取');
    expect(enUS.firmware.flow.rollbackBuildHint).toContain('Auto Fetch');
    expect(zhCN.firmware.preflight.checks.fot_gate.passed).not.toContain('本地 .fot');
    expect(enUS.firmware.preflight.checks.fot_gate.passed.toLowerCase()).not.toContain(
      'local .fot',
    );
    expect(zhCN.firmware.statusNotices.rollbackSelected).toContain('自动获取');
    expect(enUS.firmware.statusNotices.rollbackSelected.toLowerCase()).toContain('auto-fetch');

    store.destroy();
  });

  it('W111 拓扑指纹与 TOCTOU 失效保护：切源/插线/断连/切轨道即失效，慢竞态丢弃且 OTA 锁定态免疫', async () => {
    const btSnap = {
      connected: true,
      transportMode: 'ble_gatt',
      inputSource: 'Bluetooth' as const,
      firmwareTrack: 'Stock125' as const,
    };
    expect(classifyOtaTransportMode(false, 'ble_gatt')).toBe('disconnected');
    expect(classifyOtaTransportMode(true, 'ble_gatt')).toBe('ble');
    expect(classifyOtaTransportMode(true, 'usb_hid')).toBe('usb');
    expect(classifyOtaTransportMode(true, 'usb+ble')).toBe('dual');
    expect(classifyOtaTransportMode(true, 'dual')).toBe('dual');

    const kBt = buildOtaLinkKey(btSnap, false);
    expect(kBt).toBe('1|ble|Bluetooth|Stock125|0');
    expect(buildOtaLinkKey({ ...btSnap, inputSource: 'Usb' }, false)).not.toBe(kBt);
    expect(buildOtaLinkKey({ ...btSnap, inputSource: 'Aux' }, false)).not.toBe(kBt);
    expect(buildOtaLinkKey({ ...btSnap, inputSource: 'Optical' }, false)).not.toBe(kBt);
    expect(buildOtaLinkKey({ ...btSnap, inputSource: 'Coax' }, false)).not.toBe(kBt);
    expect(buildOtaLinkKey({ ...btSnap, transportMode: 'usb_hid' }, false)).not.toBe(kBt);
    expect(buildOtaLinkKey({ ...btSnap, transportMode: 'usb+ble' }, false)).not.toBe(kBt);
    expect(buildOtaLinkKey({ ...btSnap, connected: false }, false)).not.toBe(kBt);
    expect(buildOtaLinkKey({ ...btSnap, firmwareTrack: 'V2Full' }, false)).not.toBe(kBt);
    expect(buildOtaLinkKey(btSnap, true)).not.toBe(kBt);

    let liveLinkKey = kBt;
    const transport = new MockStudioTransport('Stock125');
    const store = new OtaStore({ getLinkKey: () => liveLinkKey });
    store.attachTransport(transport);
    store.inspectFotBytes('MM3A-1.2.5-v2-full.fot', makeValidFotBuffer());

    // 1. 首次建立拓扑指纹并跑通预检与 5 项勾选
    expect(store.syncDeviceLinkState(kBt)).toBe(false);
    const btPreflight = await store.runPreflight();
    expect(btPreflight?.ready).toBe(true);
    expect(store.statusNotice).toEqual({ kind: 'preflight_ready' });
    for (let i = 0; i < OTA_SAFETY_STEP_COUNT; i += 1) {
      store.toggleStep(i);
    }
    expect(store.allChecked).toBe(true);

    // 2. 相同拓扑指纹不会误清预检或勾选
    expect(store.syncDeviceLinkState(kBt)).toBe(false);
    expect(store.preflight?.ready).toBe(true);
    expect(store.allChecked).toBe(true);

    // 3. 切到 USB：立即清空预检与过期 preflight_ready 提示，仅重置 01/02 强相关勾选
    const kUsb = buildOtaLinkKey({ ...btSnap, inputSource: 'Usb' }, false);
    liveLinkKey = kUsb;
    expect(store.syncDeviceLinkState(kUsb)).toBe(true);
    expect(store.preflight).toBeNull();
    expect(store.statusNotice).toBeNull();
    expect(store.checklist).toEqual([false, false, true, true, true]);
    expect(store.canStartFlash).toBe(false);

    // 4. 慢预检竞态（LatestRequestGate）：蓝牙挂起未返回时切到 USB，迟到的蓝牙 ready:true 必须被丢弃
    let resolveSlowBt!: (v: OtaPreflightDto) => void;
    let resolveFastUsb!: (v: OtaPreflightDto) => void;
    const slowBt = new Promise<OtaPreflightDto>((r) => {
      resolveSlowBt = r;
    });
    const fastUsb = new Promise<OtaPreflightDto>((r) => {
      resolveFastUsb = r;
    });
    const preflightSpy = vi
      .spyOn(transport, 'runOtaPreflight')
      .mockReturnValueOnce(slowBt)
      .mockReturnValueOnce(fastUsb);

    liveLinkKey = kBt;
    store.syncDeviceLinkState(kBt);
    const pBt = store.runPreflight();
    expect(store.isRunningPreflight).toBe(true);

    liveLinkKey = kUsb;
    store.syncDeviceLinkState(kUsb);
    // 切换拓扑后必须立即解除 isRunningPreflight，防止后续重检被锁死
    expect(store.isRunningPreflight).toBe(false);

    const pUsb = store.runPreflight();
    expect(store.isRunningPreflight).toBe(true);
    resolveFastUsb({
      ready: false,
      fotPath: store.activeFotPath,
      bleConnected: true,
      usbDisconnected: false,
      gaiaCoreVerified: true,
      batteryOrAcStable: true,
      fotVerified: true,
      blockingReason: 'usb_still_connected',
      checks: [],
      warnings: [],
    });
    await pUsb;
    expect(store.preflight?.ready).toBe(false);
    expect(store.isRunningPreflight).toBe(false);

    resolveSlowBt({
      ready: true,
      fotPath: store.activeFotPath,
      bleConnected: true,
      usbDisconnected: true,
      gaiaCoreVerified: true,
      batteryOrAcStable: true,
      fotVerified: true,
      blockingReason: null,
      checks: [],
      warnings: [],
    });
    await pBt;
    expect(store.preflight?.ready).toBe(false);
    expect(store.preflight?.blockingReason).toBe('usb_still_connected');
    expect(preflightSpy).toHaveBeenCalledTimes(2);

    // 5. getLinkKey 双保险：即使未显式调 syncDeviceLinkState，await 期间发生拓扑漂移仍丢弃过期结果
    let resolveDrift!: (v: OtaPreflightDto) => void;
    preflightSpy.mockReturnValueOnce(
      new Promise<OtaPreflightDto>((r) => {
        resolveDrift = r;
      }),
    );
    liveLinkKey = kBt;
    store.syncDeviceLinkState(kBt);
    const pDrift = store.runPreflight();
    liveLinkKey = buildOtaLinkKey({ ...btSnap, inputSource: 'Aux' }, false);
    resolveDrift({
      ready: true,
      fotPath: store.activeFotPath,
      bleConnected: true,
      usbDisconnected: true,
      gaiaCoreVerified: true,
      batteryOrAcStable: true,
      fotVerified: true,
      blockingReason: null,
      checks: [],
      warnings: [],
    });
    await pDrift;
    expect(store.preflight).toBeNull();

    // 6. OTA 锁定态绝对免疫：handshaking / streaming / post_commit_hold 期间断连或切源绝不清状态
    for (const phase of ['handshaking', 'streaming', 'post_commit_hold'] as const) {
      store.syncOtaStatus({
        phase: 'idle',
        blocksSent: 0,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      });
      store.preflight = {
        ready: true,
        fotPath: store.activeFotPath,
        bleConnected: true,
        usbDisconnected: true,
        gaiaCoreVerified: true,
        batteryOrAcStable: true,
        fotVerified: true,
        blockingReason: null,
        checks: [],
        warnings: [],
      };
      store.checklist = [true, true, true, true, true];
      store.syncOtaStatus({
        phase,
        blocksSent: phase === 'handshaking' ? 0 : 100,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: phase === 'post_commit_hold' ? 5_000 : 0,
        lastError: null,
      });
      expect(
        store.syncDeviceLinkState(buildOtaLinkKey({ ...btSnap, connected: false }, false)),
      ).toBe(false);
      expect(store.invalidatePreflightOnLinkChange()).toBe(false);
      expect(store.preflight?.ready).toBe(true);
      expect(store.checklist).toEqual([true, true, true, true, true]);
    }

    store.destroy();
  });

  it('W112 连续两轮 OTA：终态自动复位、屏蔽延迟终态回推、精准 stock-1.2.5 第 04 项文案且活跃态免疫', async () => {
    vi.useFakeTimers();
    let liveTrack: FirmwareTrack = 'Stock125';
    const base = new MockStudioTransport('Stock125');
    const store = new OtaStore({ getSourceTrack: () => liveTrack });
    store.attachTransport(base);

    // 验证 stock-1.2.5 第 04 项精准文案（不含「生成」），且 v2-full 仍保持补丁生成文案
    expect(formatOtaFirmwareSafetyStep('auto_cache', zhCN, 'stock-1.2.5')).toBe(
      '已加载本地缓存官方 1.2.5 固件并通过完整性校验',
    );
    expect(formatOtaFirmwareSafetyStep('auto_cache', zhCN, 'stock-1.2.5')).not.toContain('生成');
    expect(formatOtaFirmwareSafetyStep('auto_cache', enUS, 'stock-1.2.5')).toBe(
      'Loaded cached official 1.2.5 firmware with integrity verified',
    );
    expect(formatOtaFirmwareSafetyStep('auto_download', zhCN, 'stock-1.2.5')).toBe(
      '已从官方源下载官方 1.2.5 固件并通过完整性校验',
    );
    expect(formatOtaFirmwareSafetyStep('auto_download', zhCN, 'stock-1.2.5')).not.toContain('生成');
    expect(formatOtaFirmwareSafetyStep('auto_download', enUS, 'stock-1.2.5')).toBe(
      'Downloaded official 1.2.5 firmware from official source with integrity verified',
    );
    expect(formatOtaFirmwareSafetyStep('auto_cache', zhCN, 'v2-full')).toBe(
      '已使用本地缓存官方基线生成目标固件，并通过完整性校验',
    );

    // Round 1：准备 v2-full -> 预检 -> 勾 5 项 -> handshaking -> streaming -> post_commit_hold -> completed (1674/1674)
    await store.prepareOfficialFirmware();
    const r1Preflight = await store.runPreflight();
    expect(r1Preflight?.ready).toBe(true);
    for (let i = 0; i < OTA_SAFETY_STEP_COUNT; i += 1) store.toggleStep(i);

    const startSpy = vi.spyOn(base, 'startBleFf15Ota').mockResolvedValue({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });

    await store.startBleFf15Ota();
    expect(store.isOtaActive).toBe(true);
    expect(store.sourceTrack).toBe('Stock125');

    // 活跃态免疫：handshaking / streaming / post_commit_hold 期间绝不可复位
    store.syncOtaStatus({
      phase: 'streaming',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.resetTerminalProgressIfIdle()).toBe(false);
    expect(store.otaProgress.phase).toBe('streaming');
    expect(store.otaProgress.blocksSent).toBe(FOT_CONSTANTS.BLOCKS);

    store.syncOtaStatus({
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 5_000,
      lastError: null,
    });
    expect(store.resetTerminalProgressIfIdle()).toBe(false);
    expect(store.isPostCommitHolding).toBe(true);

    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.otaProgress.phase).toBe('completed');
    expect(store.progressPercent).toBe(100);
    expect(store.statusNotice?.kind).toBe('ota_completed');

    // Round 2（不重建 OtaStore 实例！）：切换回滚 stock-1.2.5 -> 进度条立即清零
    liveTrack = 'V2Full';
    store.selectRollbackStock125();
    expect(store.otaProgress.phase).toBe('idle');
    expect(store.otaProgress.blocksSent).toBe(0);
    expect(store.progressPercent).toBe(0);
    expect(store.sourceTrack).toBeNull();
    expect(store.statusNotice).toEqual({ kind: 'rollback_selected' });

    // 连续收到后端延迟推来的陈旧 completed / idle / failed / preview_simulated 快照 -> 绝不复活！
    for (const stale of [
      {
        phase: 'completed' as const,
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      },
      {
        phase: 'idle' as const,
        blocksSent: 0,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      },
      {
        phase: 'completed' as const,
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      },
      {
        phase: 'failed' as const,
        blocksSent: 500,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: 'stale err',
      },
    ]) {
      store.syncOtaStatus(stale);
      expect(store.otaProgress.phase).toBe('idle');
      expect(store.otaProgress.blocksSent).toBe(0);
      expect(store.statusNotice).toEqual({ kind: 'rollback_selected' });
    }

    // 准备缓存官方 1.2.5 -> 验证 04. 文案与预检期间仍保持 idle 0%
    await store.prepareOfficialFirmware();
    expect(store.preparedSource).toBe('auto_cache');
    expect(formatOtaSafetySteps(store.preparedSource, zhCN, store.selectedTarget)[3]).toBe(
      '已加载本地缓存官方 1.2.5 固件并通过完整性校验',
    );
    expect(store.otaProgress.phase).toBe('idle');

    const r2Preflight = await store.runPreflight();
    expect(r2Preflight?.ready).toBe(true);
    expect(store.otaProgress.phase).toBe('idle');

    // 重新勾选 01/02/04 项发起 Round 2 -> 正常解除抑制并从 0% 推进至 100%，且 sourceTrack 更新为 V2Full
    expect(store.checklist[0]).toBe(false);
    expect(store.checklist[1]).toBe(false);
    expect(store.checklist[3]).toBe(false);
    store.toggleStep(0);
    store.toggleStep(1);
    store.toggleStep(3);
    expect(store.allChecked).toBe(true);
    await store.startBleFf15Ota();
    expect(startSpy).toHaveBeenCalledTimes(2);
    expect(store.otaProgress.phase).toBe('handshaking');
    expect(store.otaProgress.blocksSent).toBe(0);
    expect(store.sourceTrack).toBe('V2Full');

    store.syncOtaStatus({
      phase: 'streaming',
      blocksSent: 837,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.progressPercent).toBe(50);

    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.otaProgress.phase).toBe('completed');
    expect(store.statusNotice).toEqual({
      kind: 'ota_completed',
      target: 'stock-1.2.5',
      sourceTrack: 'V2Full',
    });

    // failed / preview_simulated 终态后经任一新一轮入口同样清零复位
    store.syncOtaStatus({
      phase: 'failed',
      blocksSent: 400,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: 'link dropped',
    });
    store.selectTarget('v2-lite');
    expect(store.otaProgress.phase).toBe('idle');
    expect(store.otaProgress.blocksSent).toBe(0);
    expect(store.otaProgress.lastError).toBeNull();
    expect(store.statusNotice).toBeNull();

    store.syncOtaStatus({
      phase: 'preview_simulated',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    store.inspectFotBytes('MM3A-1.2.5.fot', makeValidFotBuffer());
    expect(store.otaProgress.phase).toBe('idle');
    expect(store.otaProgress.blocksSent).toBe(0);

    store.syncOtaStatus({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    await store.inspectFotPath('/firmware/MM3A-1.2.5.fot');
    expect(store.otaProgress.phase).toBe('idle');

    store.syncOtaStatus({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    await store.buildOfflinePatch('v2-full', '/firmware/MM3A-1.2.5.fot', false);
    expect(store.otaProgress.phase).toBe('idle');

    store.destroy();
  });

  it('post_commit_hold 本地倒计时推进 6_000ms 未收到后端 completed 时保持锁定且不重入二次倒计时', () => {
    vi.useFakeTimers();
    try {
      const store = new OtaStore();
      store.syncOtaStatus({
        phase: 'post_commit_hold',
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 5_000,
        lastError: null,
      });
      expect(store.isOtaActive).toBe(true);
      expect(store.isPostCommitHolding).toBe(true);

      vi.advanceTimersByTime(6_000);
      expect(store.otaProgress.phase).toBe('post_commit_hold');
      expect(store.otaProgress.holdRemainingMs).toBe(0);
      expect(store.isOtaActive).toBe(true);
      expect(store.canStartFlash).toBe(false);

      // 后端补推 post_commit_hold 快照时绝不二次拉起 5 秒倒计时
      store.syncOtaStatus({
        phase: 'post_commit_hold',
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 200,
        lastError: null,
      });
      expect(store.otaProgress.phase).toBe('post_commit_hold');
      expect(store.otaProgress.holdRemainingMs).toBe(0);
      expect(store.isOtaActive).toBe(true);

      // 仅收到后端 completed 权威终态后才解锁
      store.syncOtaStatus({
        phase: 'completed',
        blocksSent: FOT_CONSTANTS.BLOCKS,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      });
      expect(store.otaProgress.phase).toBe('completed');
      expect(store.isOtaActive).toBe(false);
      expect(store.isPostCommitHolding).toBe(false);
      store.destroy();
    } finally {
      vi.useRealTimers();
    }
  });

  it('下载官方 1.2.6 原厂固件后准确显示版本号，不误标为 1.2.5 或 unknown', async () => {
    const transport = new MockStudioTransport('Stock125');
    vi.spyOn(transport, 'prepareOfficialFirmware').mockResolvedValueOnce({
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

    const store = new OtaStore();
    store.attachTransport(transport);
    store.selectRollbackStock125();
    const prepared = await store.prepareOfficialFirmware({ preferLatestStock: true });
    expect(prepared?.baselineVersion).toBe('1.2.6');
    expect(store.preparedBaselineVersion).toBe('1.2.6');
    expect(
      formatOtaDetectedProfileLabel('unknown', 'stock-1.2.5', store.preparedBaselineVersion, zhCN),
    ).toBe('原厂 1.2.6');
    expect(
      formatOtaDetectedProfileLabel('unknown', 'stock-1.2.5', store.preparedBaselineVersion, enUS),
    ).toBe('Stock 1.2.6');
    expect(formatOtaTargetDisplayLabel('stock-1.2.5', store.preparedBaselineVersion, zhCN)).toBe(
      '原厂 1.2.6',
    );
    expect(formatOtaTargetDisplayLabel('stock-1.2.5', store.preparedBaselineVersion, enUS)).toBe(
      'Stock 1.2.6',
    );
    expect(
      formatOtaFirmwareSafetyStep(
        store.preparedSource,
        zhCN,
        'stock-1.2.5',
        store.preparedBaselineVersion,
      ),
    ).toBe('已从官方源下载官方 1.2.6 固件并通过完整性校验');
    expect(
      formatOtaFirmwareSafetyStep(
        store.preparedSource,
        enUS,
        'stock-1.2.5',
        store.preparedBaselineVersion,
      ),
    ).toBe('Downloaded official 1.2.6 firmware from official source with integrity verified');
    store.clearFot();
    expect(store.preparedBaselineVersion).toBeNull();
    store.destroy();
  });

  it('移动端真机（isPreview=false, isMobile=true）导入本地 .fot 走 file_input 并落盘获取真实沙盒路径', async () => {
    const transport = new MockStudioTransport('Stock125');
    Object.defineProperty(transport, 'isPreview', { value: false, configurable: true });
    const pickSpy = vi.spyOn(transport, 'pickFotFile');
    const importSpy = vi.spyOn(transport, 'importFotBytes');

    const store = new OtaStore({ getIsMobile: () => true });
    store.attachTransport(transport);

    const outcome = await store.pickAndInspectFot('选择固件');
    expect(outcome).toBe('use_file_input');
    expect(pickSpy).not.toHaveBeenCalled();

    const validFile = new File([makeValidFotBuffer()], 'MM3A-1.2.5.fot');
    const res = await store.inspectFotFile(validFile);
    expect(res?.valid).toBe(true);
    expect(importSpy).toHaveBeenCalledTimes(1);
    expect(store.activeFotPath).toMatch(/^\/mock\/firmware\/imported\/.+\.fot$/);
    store.destroy();
  });

  it('完刷后重启断连->重连状态机：保留完成页预检与 5/5 确认，离开后强制复位防二次误刷', async () => {
    const btV2Snap = {
      connected: true,
      transportMode: 'ble_gaia',
      inputSource: 'Bluetooth' as const,
      firmwareTrack: 'V2Full' as const,
    };
    const kOnlineV2 = buildOtaLinkKey(btV2Snap, false);
    const kOffline = buildOtaLinkKey({ ...btV2Snap, connected: false }, false);
    const kOnlineStock = buildOtaLinkKey({ ...btV2Snap, firmwareTrack: 'Stock125' }, false);

    let liveLinkKey = kOnlineV2;
    const transport = new MockStudioTransport('V2Full');
    const store = new OtaStore({
      getSourceTrack: () => 'V2Full',
      getLinkKey: () => liveLinkKey,
    });
    store.attachTransport(transport);

    await store.prepareOfficialFirmware();
    store.syncDeviceLinkState(kOnlineV2);
    const preflight = await store.runPreflight();
    expect(preflight?.ready).toBe(true);
    for (let i = 0; i < OTA_SAFETY_STEP_COUNT; i += 1) store.toggleStep(i);
    expect(store.canStartFlash).toBe(true);

    vi.spyOn(transport, 'startBleFf15Ota').mockResolvedValueOnce({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    await store.startBleFf15Ota();

    store.syncOtaStatus({
      phase: 'streaming',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    store.syncOtaStatus({
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 5_000,
      lastError: null,
    });
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });

    // 1. 刚进入 completed（设备尚未断连）-> waiting_reboot，禁止二次直刷且 5/5 只读
    expect(store.postOtaReconnectState).toBe('waiting_reboot');
    expect(store.pendingPostOtaLinkReset).toBe(false);
    expect(store.canStartFlash).toBe(false);
    store.toggleStep(0);
    expect(store.checklist).toEqual([true, true, true, true, true]);

    // 2. 音箱重启断连 -> reconnecting，绝不清空 preflight 或取消 01/02 勾选
    liveLinkKey = kOffline;
    expect(store.syncDeviceLinkState(kOffline)).toBe(false);
    expect(store.postOtaReconnectState).toBe('reconnecting');
    expect(store.pendingPostOtaLinkReset).toBe(true);
    expect(store.preflight?.ready).toBe(true);
    expect(store.checklist).toEqual([true, true, true, true, true]);
    expect(store.canStartFlash).toBe(false);

    // 重复收到后端 completed 快照绝不把 reconnecting 倒回 waiting_reboot
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.postOtaReconnectState).toBe('reconnecting');

    // 3. 音箱重启完成并重新连回 -> reconnected，仍保留展示态且绝不允许直接发起二次刷机
    liveLinkKey = kOnlineV2;
    expect(store.syncDeviceLinkState(kOnlineV2)).toBe(false);
    expect(store.postOtaReconnectState).toBe('reconnected');
    expect(store.pendingPostOtaLinkReset).toBe(true);
    expect(store.preflight?.ready).toBe(true);
    expect(store.checklist).toEqual([true, true, true, true, true]);
    expect(store.canStartFlash).toBe(false);

    // 4. 离开 completed 终态（resetTerminalProgressIfIdle）-> 铁律复位：清空 preflight + 重置 01/02
    expect(store.resetTerminalProgressIfIdle()).toBe(true);
    expect(store.otaProgress.phase).toBe('idle');
    expect(store.postOtaReconnectState).toBe('idle');
    expect(store.pendingPostOtaLinkReset).toBe(false);
    expect(store.preflight).toBeNull();
    expect(store.checklist).toEqual([false, false, true, true, true]);
    expect(store.canStartFlash).toBe(false);

    // 5. 若轮询跳过短暂断连窗口、直接观测到轨道由 Stock125 切为 V2Full，仍立即推进至 reconnected
    liveLinkKey = kOnlineStock;
    store.syncDeviceLinkState(kOnlineStock);
    await store.runPreflight();
    store.toggleStep(0);
    store.toggleStep(1);
    expect(store.canStartFlash).toBe(true);
    store.syncOtaStatus({
      phase: 'streaming',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.postOtaReconnectState).toBe('waiting_reboot');
    liveLinkKey = kOnlineV2;
    expect(store.syncDeviceLinkState(kOnlineV2)).toBe(false);
    expect(store.postOtaReconnectState).toBe('reconnected');
    expect(store.pendingPostOtaLinkReset).toBe(true);
    expect(store.preflight?.ready).toBe(true);
    expect(store.checklist).toEqual([true, true, true, true, true]);

    // 6. 若在 post_commit_hold 期间就已断连，进入 completed 时直接处于 reconnecting 并在上线后切为 reconnected
    store.resetTerminalProgressIfIdle();
    liveLinkKey = kOnlineV2;
    store.syncDeviceLinkState(kOnlineV2);
    store.syncOtaStatus({
      phase: 'post_commit_hold',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 5_000,
      lastError: null,
    });
    liveLinkKey = kOffline;
    expect(store.syncDeviceLinkState(kOffline)).toBe(false);
    store.syncOtaStatus({
      phase: 'completed',
      blocksSent: FOT_CONSTANTS.BLOCKS,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    });
    expect(store.postOtaReconnectState).toBe('reconnecting');
    expect(store.pendingPostOtaLinkReset).toBe(true);
    liveLinkKey = kOnlineV2;
    expect(store.syncDeviceLinkState(kOnlineV2)).toBe(false);
    expect(store.postOtaReconnectState).toBe('reconnected');

    store.destroy();
  });
});
