import { afterEach, describe, expect, it, vi } from 'vitest';
import { FOT_CONSTANTS } from '../constants';
import { enUS, zhCN } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import { OTA_SAFETY_STEP_COUNT, OtaStore, precheckFotBuffer } from '../stores/ota.svelte';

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
    expect(zhJoined).toContain('BLE FF15');
    expect(zhJoined).toContain('拔除');
    expect(zhJoined).toContain('90 8B FF');
    expect(zhJoined).not.toContain('USB-C 数据线直连');

    const enJoined = enUS.firmware.step2.safetySteps.join(' ');
    expect(enJoined).toContain('BLE FF15');
    expect(enJoined.toLowerCase()).toContain('unplugged');
    expect(enJoined).toContain('90 8B FF');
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

  it('仅当加载合法 .fot 且全部 5 项均手动勾选后才允许触发刷机', () => {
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
    expect(store.canStartFlash).toBe(true);

    store.toggleStep(1);
    expect(store.canStartFlash).toBe(false);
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

    // 满 5 秒后安全结束
    vi.advanceTimersByTime(2_500);
    expect(store.isPostCommitHolding).toBe(false);
    expect(store.otaProgress.phase).toBe('completed');
    expect(store.statusNotice?.kind).toBe('ota_completed');

    // 一键切换回滚原厂 1.2.5
    store.selectRollbackStock125();
    expect(store.selectedTarget).toBe('stock-1.2.5');
    expect(store.xresSilentPack).toBe(false);

    store.destroy();
  });
});
