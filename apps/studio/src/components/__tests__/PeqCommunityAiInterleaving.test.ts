import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  capabilitiesForTrack,
  createDisconnectedSnapshot,
  createFlatPeqBands,
} from '../../lib/constants';
import type { TracingStudioTransport } from '../../lib/dev/tracing-transport';
import type { MockStudioTransport } from '../../lib/mock-transport';
import {
  aiStore,
  communityStore,
  deviceStore,
  eqWorkbenchStore,
  i18nStore,
  otaStore,
  unmountStudioStores,
} from '../../lib/stores';
import type { PeqBand } from '../../lib/types';
import EqCommunityView from '../EqCommunityView.svelte';

async function flushAsync(turns = 4): Promise<void> {
  for (let i = 0; i < turns; i += 1) {
    await Promise.resolve();
    await new Promise((r) => setTimeout(r, 0));
  }
  flushSync();
}

function makeCustom18Bands(): PeqBand[] {
  const bands = createFlatPeqBands();
  while (bands.length < 18) {
    bands.push({
      index: bands.length,
      freq_hz: Math.min(16_000, 1_000 + (bands.length - 8) * 1_200),
      q: 1.4,
      gain_db: 0,
      filter_type: 'Peaking',
    });
  }
  bands[0] = { ...bands[0], freq_hz: 85, gain_db: 3.5, q: 1.2, filter_type: 'Peaking' };
  bands[10] = { ...bands[10], freq_hz: 4_200, gain_db: -2.5, q: 2.0, filter_type: 'Peaking' };
  return bands;
}

describe('P0/P1 PEQ + 社区 + AI + 轨道降级 + OTA/断连跨功能交杂黑盒集成测试', () => {
  let host: HTMLDivElement;
  let mounted: Array<ReturnType<typeof mount>> = [];
  let mock: MockStudioTransport;
  let tracing: TracingStudioTransport;

  beforeEach(async () => {
    host = document.createElement('div');
    document.body.appendChild(host);
    mounted = [];
    i18nStore.setLocale('zh-CN');

    tracing = (await deviceStore.init()) as TracingStudioTransport;
    mock = tracing.getInnerTransport() as MockStudioTransport;
    otaStore.attachTransport(tracing);
    await eqWorkbenchStore.attachTransport(tracing);
    await aiStore.attachTransport(tracing);
    deviceStore.activeSection = 'eq_community';
    flushSync();
  });

  afterEach(async () => {
    for (const inst of mounted) {
      await unmount(inst);
    }
    mounted = [];
    unmountStudioStores();
    deviceStore.snapshot = createDisconnectedSnapshot();
    tracing.dispose();
    host.remove();
    vi.restoreAllMocks();
  });

  it('18 段 PEQ 编辑 -> 实时 RAM 直通对比 -> 社区预设预览 -> 退出预览完整还原 18 段原始草稿', async () => {
    const original18 = makeCustom18Bands();
    await deviceStore.applyPeqBands(original18, -3.5, false);
    eqWorkbenchStore.syncFromDevice(deviceStore.snapshot.peqBands, deviceStore.snapshot.preGainDb);
    flushSync();

    mounted.push(mount(EqCommunityView, { target: host }));
    await flushAsync();

    // 用户进一步编辑第 11 段（索引 10，超出原厂 8 段上限）产生未写入草稿
    eqWorkbenchStore.updateBand(10, { gain_db: -4.0 });
    flushSync();
    expect(eqWorkbenchStore.dirty).toBe(true);
    expect(eqWorkbenchStore.bands[10].gain_db).toBeCloseTo(-4.0, 2);

    // 1. 点击真实 DOM 实时直通（Bypass）按钮：必须发送 persist=false 仅写 RAM，且本地 18 段草稿不被平直快照覆盖
    tracing.clearTrace();
    const bypassBtn = host.querySelector<HTMLButtonElement>('[data-testid="eq-pro-bypass-btn"]');
    expect(bypassBtn).not.toBeNull();
    bypassBtn?.click();
    await flushAsync();

    const bypassCalls = tracing
      .getTrace()
      .filter((e) => e.kind === 'ipc' && e.method === 'applyPeqBands');
    expect(bypassCalls.length).toBe(1);
    expect((bypassCalls[0].args as unknown[])?.[2]).toBe(false);
    expect(eqWorkbenchStore.bands.length).toBe(18);
    expect(eqWorkbenchStore.bands[10].gain_db).toBeCloseTo(-4.0, 2);

    // 关闭直通
    bypassBtn?.click();
    await flushAsync();

    // 2. 加载一个社区 8 段预设进入预览沙箱
    await communityStore.loadState();
    const firstPreset = communityStore.presets[0];
    expect(firstPreset).toBeDefined();
    eqWorkbenchStore.loadExternalPreset(
      firstPreset.bands,
      firstPreset.preGainDb,
      firstPreset.title,
      { title: firstPreset.title, author: firstPreset.author, presetId: firstPreset.id },
    );
    flushSync();
    expect(host.querySelector('[data-testid="eq-preview-source-banner"]')).not.toBeNull();

    // 3. 点击“退出预览”按钮：必须精准还原进入预览前的 18 段编辑草稿（含第 11 段 -4.0 dB）
    const exitPreviewBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="eq-preview-exit-btn"]',
    );
    expect(exitPreviewBtn).not.toBeNull();
    exitPreviewBtn?.click();
    flushSync();

    expect(host.querySelector('[data-testid="eq-preview-source-banner"]')).toBeNull();
    expect(eqWorkbenchStore.bands.length).toBe(18);
    expect(eqWorkbenchStore.bands[10].gain_db).toBeCloseTo(-4.0, 2);
  });

  it('PEQ 编辑途中触发 OTA 锁定或设备断连：立即封锁硬件写入按钮、零写 IPC 泄露且不丢失本地草稿', async () => {
    mounted.push(mount(EqCommunityView, { target: host }));
    await flushAsync();

    eqWorkbenchStore.updateBand(0, { gain_db: 5.5 });
    eqWorkbenchStore.loadExternalPreset(createFlatPeqBands().slice(0, 8), -1, 'Temp Preview', {
      title: 'Temp Preview',
      presetId: 'p-1',
    });
    flushSync();

    // 1. 途中进入 OTA 锁定态
    mock.setMockOtaPhase('streaming');
    await flushAsync();
    tracing.clearTrace();

    expect(deviceStore.isOtaLocked).toBe(true);
    expect(deviceStore.canWritePeqHardware).toBe(false);
    // OTA 锁期间快速写入按钮被移除或禁用，且绝不向音箱发送 applyPeqBands
    const quickWriteBtnDuringOta = host.querySelector<HTMLButtonElement>(
      '[data-testid="eq-preview-quick-write-btn"]',
    );
    expect(quickWriteBtnDuringOta === null || quickWriteBtnDuringOta.disabled).toBe(true);
    quickWriteBtnDuringOta?.click();
    await flushAsync();

    expect(
      tracing.getTrace().filter((e) => e.kind === 'ipc' && e.method === 'applyPeqBands'),
    ).toHaveLength(0);

    // 退出 OTA 锁后改为设备断连：写入同样锁定且本地草稿不受破坏
    mock.setMockOtaPhase('idle');
    mock.setDisconnected(true);
    await flushAsync();

    expect(deviceStore.isOnline).toBe(false);
    expect(deviceStore.canWritePeqHardware).toBe(false);
    const quickWriteBtnOffline = host.querySelector<HTMLButtonElement>(
      '[data-testid="eq-preview-quick-write-btn"]',
    );
    expect(quickWriteBtnOffline === null || quickWriteBtnOffline.disabled).toBe(true);

    // 退出预览仍还原用户本地草稿（5.5 dB）
    host.querySelector<HTMLButtonElement>('[data-testid="eq-preview-exit-btn"]')?.click();
    flushSync();
    expect(eqWorkbenchStore.bands[0].gain_db).toBeCloseTo(5.5, 2);
  });

  it('社区与 AI 接口故障严格隔离，不得污染在线音箱连接状态（deviceStore.hardwareError 保持 null）', async () => {
    mounted.push(mount(EqCommunityView, { target: host }));
    await flushAsync();
    expect(deviceStore.isOnline).toBe(true);
    expect(deviceStore.hardwareError).toBeNull();

    // 注入社区列表 502 与 AI 调音请求超时
    tracing.injectError('listCommunityPresets', {
      code: 'TRANSPORT_IO',
      message: '502 Bad Gateway',
      recoverable: true,
      details: { status: 502 },
    });
    await communityStore.loadState();
    flushSync();
    expect(communityStore.error).not.toBeNull();
    expect(deviceStore.hardwareError).toBeNull();
    expect(deviceStore.isOnline).toBe(true);

    tracing.injectError('aiSuggestPeq', {
      code: 'TRANSPORT_IO',
      message: 'ai upstream timeout',
      recoverable: true,
    });
    await aiStore.suggestPeq({
      prompt: '更暖一点',
      context: {
        connected: true,
        inputSource: 'Usb',
        masterVolume: 75,
        masterVolumeMax: 100,
        muted: false,
        eqPreset: 'CustomPeq',
        firmwareTrack: 'V2Full',
        locale: 'zh-CN',
        localHour: 14,
      },
    });
    flushSync();
    expect(aiStore.lastError).not.toBeNull();
    expect(deviceStore.hardwareError).toBeNull();
    expect(deviceStore.isOnline).toBe(true);

    // 轨道降级到 Stock125 时直通降级为纯预览，不产生硬件写入
    mock.emitExternalSnapshot({
      ...structuredClone(mock.state),
      revision: mock.state.revision + 1,
      firmwareTrack: 'Stock125',
      capabilities: capabilitiesForTrack('Stock125'),
    });
    await flushAsync();
    tracing.clearTrace();

    const bypassBtn = host.querySelector<HTMLButtonElement>('[data-testid="eq-pro-bypass-btn"]');
    bypassBtn?.click();
    await flushAsync();
    expect(
      tracing.getTrace().filter((e) => e.kind === 'ipc' && e.method === 'applyPeqBands'),
    ).toHaveLength(0);
  });
});
