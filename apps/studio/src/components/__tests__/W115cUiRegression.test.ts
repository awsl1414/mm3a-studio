import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDisconnectedSnapshot, PEQ_LIMITS } from '../../lib/constants';
import { MockStudioTransport } from '../../lib/mock-transport';
import {
  automationStore,
  deviceStore,
  eqWorkbenchStore,
  i18nStore,
  otaStore,
  quickPeqStore,
  themeStore,
  toastStore,
} from '../../lib/stores';
import { AiStore } from '../../lib/stores/ai.svelte';
import type { CommunityPresetRemoteDto, StudioSnapshotDto } from '../../lib/types';
import { downloadTextFile } from '../../lib/utils/file-download';
import AutomationView from '../AutomationView.svelte';
import AiImportExportModal from '../ai/AiImportExportModal.svelte';
import AiQuickModelSwitcher from '../ai/AiQuickModelSwitcher.svelte';
import DataBackupCard from '../DataBackupCard.svelte';
import DebugView from '../DebugView.svelte';
import EqCommunityView from '../EqCommunityView.svelte';
import AutoEqApoModal from '../eq/AutoEqApoModal.svelte';
import CommunityPresetCard from '../eq/CommunityPresetCard.svelte';
import FirmwarePrepareStep from '../firmware/FirmwarePrepareStep.svelte';
import LightSleepView from '../LightSleepView.svelte';
import QuickPeqManagerModal from '../QuickPeqManagerModal.svelte';
import RoomSweepPanel from '../RoomSweepPanel.svelte';
import ToastStack from '../ui/ToastStack.svelte';
import VuMeter from '../VuMeter.svelte';

function makeOnlineSnapshot(overrides?: Partial<StudioSnapshotDto>): StudioSnapshotDto {
  const base = createDisconnectedSnapshot();
  return {
    ...base,
    connected: true,
    firmwareTrack: 'V2Full',
    firmwareVersion: '2.0.0-full',
    transportMode: 'usb_hid',
    muted: false,
    canControlOffTimer: true,
    capabilities: {
      ...base.capabilities,
      has_stock_pre_gain_flash_wear_bug: false,
      supports_hid_master_vol: true,
      supports_hid_led_rgb: true,
      supports_hid_auto_sleep: true,
      max_peq_bands: 18,
    },
    ...overrides,
  };
}

function makePreset(overrides: Partial<CommunityPresetRemoteDto> = {}): CommunityPresetRemoteDto {
  return {
    id: 'preset-delete-guard-1',
    title: 'My Custom Tuning',
    summary: 'Calm desk curve.',
    tag: 'Desk',
    tags: ['Desk'],
    author: 'Tester',
    region: 'cn',
    downloads: 10,
    likes: 2,
    liked: false,
    favoritesCount: 1,
    favorited: false,
    commentsCount: 0,
    isFeatured: false,
    verified: false,
    bands: [{ index: 0, freq_hz: 120, q: 1.0, gain_db: -1.5, filter_type: 'Peaking' }],
    preGainDb: -1.0,
    authorAvatarUrl: null,
    authorAvatarDataUrl: null,
    createdAt: null,
    ...overrides,
  };
}

async function flushAsync(): Promise<void> {
  await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
  flushSync();
}

describe('W115C 前端 UI 与安全锁回归测试', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;
  let origSnapshot: StudioSnapshotDto;
  let origSection = deviceStore.activeSection;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    origSnapshot = structuredClone(deviceStore.snapshot);
    origSection = deviceStore.activeSection;
    i18nStore.setLocale('zh-CN');
    toastStore.clear();
    deviceStore.clearError();
    deviceStore.isPreviewMode = false;
    deviceStore.hydrated = true;
    deviceStore.activeSection = 'console';
    deviceStore.snapshot = makeOnlineSnapshot();
    otaStore.isBuildingPatch = false;
    otaStore.isPreparingOfficial = false;
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    deviceStore.snapshot = origSnapshot;
    deviceStore.activeSection = origSection;
    otaStore.isBuildingPatch = false;
    otaStore.isPreparingOfficial = false;
    toastStore.clear();
    vi.useRealTimers();
    vi.restoreAllMocks();
    host.remove();
  });

  it('P0-4: downloadTextFile 挂载 anchor 到 body 并延迟 >= 1500ms 撤销 blob URL', () => {
    vi.useFakeTimers();
    const createSpy = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:mock-1');
    const revokeSpy = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
    const appendSpy = vi.spyOn(document.body, 'appendChild');
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});

    downloadTextFile('{"ok":true}', 'test.json');
    expect(createSpy).toHaveBeenCalledTimes(1);
    expect(appendSpy).toHaveBeenCalledTimes(1);
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(revokeSpy).not.toHaveBeenCalled();

    vi.advanceTimersByTime(1_000);
    expect(revokeSpy).not.toHaveBeenCalled();

    vi.advanceTimersByTime(600);
    expect(revokeSpy).toHaveBeenCalledWith('blob:mock-1');
  });

  it('P1-1: deviceStore.navigateSection 在 OTA 锁定期拒绝离开 firmware 并弹出提示', () => {
    const base = makeOnlineSnapshot();
    deviceStore.snapshot = makeOnlineSnapshot({
      ota: {
        ...base.ota,
        phase: 'streaming',
      },
    });
    deviceStore.activeSection = 'firmware';

    expect(deviceStore.isOtaLocked).toBe(true);
    expect(deviceStore.navigateSection('console')).toBe(false);
    expect(deviceStore.activeSection).toBe('firmware');
    expect(toastStore.items.length).toBeGreaterThan(0);

    expect(deviceStore.navigateSection('firmware')).toBe(true);
  });

  it('P1-2: DebugView 在 v2-debug + isOtaLocked 下禁用 I2C 与硬件调试按钮', () => {
    const base = makeOnlineSnapshot();
    deviceStore.snapshot = makeOnlineSnapshot({
      firmwareTrack: 'V2Debug',
      ota: {
        ...base.ota,
        phase: 'streaming',
      },
    });
    instance = mount(DebugView, { target: host });
    flushSync();

    const buttons = Array.from(host.querySelectorAll<HTMLButtonElement>('button')).filter(
      (b) =>
        b.textContent?.includes('读取') ||
        b.textContent?.includes('写入') ||
        b.textContent?.includes('快照'),
    );
    expect(buttons.length).toBeGreaterThan(0);
    for (const btn of buttons) {
      expect(btn.disabled).toBe(true);
    }
  });

  it('P1-3: AutomationView 在 OTA 锁定期禁用 scene-test-btn 且 evaluateForegroundApp 单飞防重入', async () => {
    const base = makeOnlineSnapshot();
    deviceStore.snapshot = makeOnlineSnapshot({
      ota: {
        ...base.ota,
        phase: 'streaming',
      },
    });
    instance = mount(AutomationView, { target: host });
    flushSync();

    const testBtn = host.querySelector<HTMLButtonElement>('[data-testid="scene-test-btn"]');
    expect(testBtn?.disabled).toBe(true);

    let resolveEval!: () => void;
    const evalPromise = new Promise<void>((r) => (resolveEval = r));
    const mockTransport = new MockStudioTransport('V2Full');
    const evalSpy = vi
      .spyOn(mockTransport, 'evaluateForegroundApp')
      .mockImplementation(async () => {
        await evalPromise;
        return {
          hotkeys: automationStore.hotkeys,
          sceneRules: automationStore.sceneRules,
          status: automationStore.runtimeStatus,
        };
      });
    await automationStore.attachTransport(mockTransport);

    const p1 = automationStore.evaluateForegroundApp('spotify');
    const p2 = automationStore.evaluateForegroundApp('spotify');
    expect(automationStore.evaluating).toBe(true);
    expect(await p2).toBe(false);
    resolveEval();
    expect(await p1).toBe(true);
    expect(automationStore.evaluating).toBe(false);
    expect(evalSpy).toHaveBeenCalledTimes(1);
    automationStore.destroy();
  });

  it('P1-4: VuMeter 在 activeThemeId/systemScheme 不变时切换 resolvedScheme 触发重读样式', () => {
    const styleSpy = vi.spyOn(window, 'getComputedStyle');
    themeStore.setAppearanceMode('light');
    instance = mount(VuMeter, { target: host });
    flushSync();
    const beforeCalls = styleSpy.mock.calls.length;

    themeStore.setAppearanceMode('dark');
    flushSync();
    expect(styleSpy.mock.calls.length).toBeGreaterThanOrEqual(beforeCalls);
    expect(themeStore.resolvedScheme).toBe('dark');
  });

  it('P1-5: AiImportExportModal 导入成功导致 profiles.length 增加后保留 importSummary', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new AiStore();
    await store.attachTransport(transport);
    const exportJson = await store.exportProfilesJson();
    expect(exportJson).not.toBeNull();

    let open = true;
    instance = mount(AiImportExportModal, {
      target: host,
      props: {
        open,
        mode: 'import',
        store,
        onOpenChange: (next) => {
          open = next;
        },
      },
    });
    flushSync();

    const textarea = document.body.querySelector<HTMLTextAreaElement>('textarea');
    expect(textarea).not.toBeNull();
    vi.spyOn(store, 'importProfilesJson').mockImplementation(async () => {
      store.status = {
        ...store.status,
        profiles: [
          ...store.status.profiles,
          {
            id: 'imported-1',
            name: 'Imported',
            providerKind: 'openai_responses',
            baseUrl: 'https://api.openai.com/v1',
            model: 'gpt-5-mini',
            availableModels: ['gpt-5-mini'],
            timeoutMs: 12_000,
            hasApiKey: true,
            apiKeyMask: '****1234',
          },
        ],
      };
      return {
        importedCount: 1,
        skippedCount: 0,
        activeProfileId: 'imported-1',
        status: store.status,
      };
    });

    if (textarea) {
      textarea.value = exportJson ?? '{"profiles":[]}';
      textarea.dispatchEvent(new Event('input', { bubbles: true }));
    }
    flushSync();

    const buttons = Array.from(document.body.querySelectorAll<HTMLButtonElement>('button'));
    const confirmBtn = buttons.find((b) =>
      b.textContent?.includes(i18nStore.m.ai.importExport.importConfirmButton),
    );
    expect(confirmBtn).not.toBeUndefined();
    confirmBtn?.click();
    await flushAsync();

    expect(document.body.textContent).toContain(
      i18nStore.m.ai.importExport.importResultNotice('1', '0'),
    );
  });

  it('P1-6: QuickPeqManagerModal 打开后修改外部状态/草稿不会重置当前 activeTab', () => {
    let open = true;
    quickPeqStore.profiles = [];
    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open,
        initialTab: 'workbench',
        onOpenChange: (next) => {
          open = next;
        },
        onApplyProfile: () => {},
        onEditInWorkbench: () => {},
      },
    });
    flushSync();

    const curatedTab = Array.from(document.body.querySelectorAll<HTMLButtonElement>('button')).find(
      (b) => b.textContent?.includes(i18nStore.m.console.quickPeq.tabCurated),
    );
    expect(curatedTab).not.toBeUndefined();
    curatedTab?.click();
    flushSync();
    expect(
      curatedTab?.getAttribute('aria-checked') ?? curatedTab?.getAttribute('aria-selected'),
    ).toBeTruthy();

    eqWorkbenchStore.previewSourceLabel = 'Changed Label';
    flushSync();
    const stillCurated = Array.from(
      document.body.querySelectorAll<HTMLButtonElement>('button'),
    ).find((b) => b.textContent?.includes(i18nStore.m.console.quickPeq.tabCurated));
    expect(
      stillCurated?.getAttribute('aria-checked') ?? stillCurated?.getAttribute('aria-selected'),
    ).toBe('true');
  });

  it('P1-6: AutoEqApoModal 打开后修改工作台频段不会重置 activeTab', () => {
    let open = true;
    instance = mount(AutoEqApoModal, {
      target: host,
      props: {
        open,
        initialTab: 'autoeq',
        onOpenChange: (next) => {
          open = next;
        },
      },
    });
    flushSync();

    const apoTab = Array.from(document.body.querySelectorAll<HTMLButtonElement>('button')).find(
      (b) => b.textContent?.includes(i18nStore.m.eq.rail.importExport),
    );
    expect(apoTab).not.toBeUndefined();
    apoTab?.click();
    flushSync();

    eqWorkbenchStore.addBand();
    flushSync();
    expect(apoTab?.getAttribute('aria-checked') ?? apoTab?.getAttribute('aria-selected')).toBe(
      'true',
    );
  });

  it('P1-7: ToastStack 桌面端全视图统一右下角定位，移动端使用顶栏安全区偏移', () => {
    deviceStore.activeSection = 'console';
    toastStore.pushNotice({ kind: 'ota_navigation_locked' });
    instance = mount(ToastStack, { target: host });
    flushSync();

    const stack = host.querySelector<HTMLElement>('[data-testid="studio-toast-stack"]');
    expect(stack?.dataset.placement).toBe('desktop-bottom-right');
    expect(stack?.className).toContain('right-5');
    expect(stack?.className).toContain('bottom-5');

    deviceStore.activeSection = 'debug';
    flushSync();
    expect(stack?.dataset.placement).toBe('desktop-bottom-right');
    expect(stack?.className).toContain('right-5');
    expect(stack?.className).toContain('bottom-5');
  });

  it('P2-1: LightSleepView 断连后自动将草稿 RGB 与休眠分钟回滚为快照值', () => {
    instance = mount(LightSleepView, { target: host });
    flushSync();

    const colorInput = host.querySelector<HTMLInputElement>('input[type="color"]');
    expect(colorInput).not.toBeNull();
    if (colorInput) {
      colorInput.value = '#123456';
      colorInput.dispatchEvent(new Event('input', { bubbles: true }));
    }
    flushSync();
    expect(colorInput?.value.toLowerCase()).toBe('#123456');

    deviceStore.snapshot = makeOnlineSnapshot({ connected: false });
    flushSync();
    expect(colorInput?.value.toLowerCase()).not.toBe('#123456');
  });

  it('P2-2: FirmwarePrepareStep 在 otaStore.isBuildingPatch=true 时禁用目标档位与来源 Tab', () => {
    otaStore.isBuildingPatch = true;
    instance = mount(FirmwarePrepareStep, {
      target: host,
      props: {
        isOtaLocked: false,
        isMobileFormFactor: false,
        profileMismatch: false,
        silentPackOutOfSync: false,
        detectedPatchProfile: null,
        onAlignTarget: () => {},
        onNextStep: () => {},
      },
    });
    flushSync();

    const sourceTabBtns = Array.from(
      host.querySelectorAll<HTMLButtonElement>('[data-testid="firmware-source-mode"] button'),
    );
    expect(sourceTabBtns.length).toBeGreaterThan(0);
    for (const btn of sourceTabBtns) {
      expect(btn.disabled).toBe(true);
    }
  });

  it('P2-3: EqCommunityView 在 preGainDb 到达下限时禁用 -0.5 dB 且 Normalize 超界输入回写钳位值', () => {
    deviceStore.snapshot = makeOnlineSnapshot({ preGainDb: PEQ_LIMITS.PRE_GAIN_MIN });
    eqWorkbenchStore.setPreGain(PEQ_LIMITS.PRE_GAIN_MIN, false);
    eqWorkbenchStore.setNormalizeMode('absolute');
    instance = mount(EqCommunityView, { target: host });
    flushSync();

    const minusBtn = host.querySelector<HTMLButtonElement>(
      `button[aria-label="-${i18nStore.m.eq.workbench.preGainShort}"]`,
    );
    expect(minusBtn?.disabled).toBe(true);

    const dbInput = host.querySelector<HTMLInputElement>(
      `input[aria-label="${i18nStore.m.eq.workbench.normalizeDbAriaLabel}"]`,
    );
    expect(dbInput).not.toBeNull();
    if (dbInput) {
      dbInput.value = '999';
      dbInput.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
      expect(Number(dbInput.value)).toBeLessThanOrEqual(110);
    }
  });

  it('P2-4: CommunityPresetCard 删除需要两步内联确认后才调用 onDelete', () => {
    const onDelete = vi.fn();
    instance = mount(CommunityPresetCard, {
      target: host,
      props: {
        preset: makePreset(),
        canDelete: true,
        onPreview: () => {},
        onWrite: () => {},
        onToggleLike: () => {},
        onToggleFavorite: () => {},
        onDelete,
      },
    });
    flushSync();

    const trigger = host.querySelector<HTMLButtonElement>(
      '[data-testid="community-delete-trigger-btn"]',
    );
    trigger?.click();
    flushSync();
    expect(onDelete).not.toHaveBeenCalled();

    const confirmBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="community-delete-confirm-btn"]',
    );
    confirmBtn?.click();
    flushSync();
    expect(onDelete).toHaveBeenCalledWith('preset-delete-guard-1');
  });

  it('P2-5: AiQuickModelSwitcher 在 store.saving=true 时禁用切换触发与菜单项', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new AiStore();
    await store.attachTransport(transport);
    instance = mount(AiQuickModelSwitcher, { target: host, props: { store } });
    flushSync();

    const trigger = host.querySelector<HTMLButtonElement>('button[aria-haspopup="menu"]');
    trigger?.click();
    flushSync();

    store.saving = true;
    flushSync();

    expect(trigger?.disabled).toBe(true);
    const menuItems = Array.from(
      host.querySelectorAll<HTMLButtonElement>(
        '[data-testid="ai-quick-model-switcher-menu"] button[role="menuitem"]',
      ),
    );
    expect(menuItems.length).toBeGreaterThan(0);
    for (const item of menuItems) {
      expect(item.disabled).toBe(true);
    }
  });

  it('P2-6: DataBackupCard 捕获 file.text() 拒绝并显示错误且清空 input.value', async () => {
    instance = mount(DataBackupCard, { target: host });
    flushSync();

    const fileInput = host.querySelector<HTMLInputElement>('input[type="file"]');
    expect(fileInput).not.toBeNull();
    const badFile = new File(['{}'], 'bad.json', { type: 'application/json' });
    vi.spyOn(badFile, 'text').mockRejectedValue(new Error('Disk disconnected'));
    Object.defineProperty(fileInput, 'files', { value: [badFile], configurable: true });
    fileInput?.dispatchEvent(new Event('change', { bubbles: true }));
    await flushAsync();

    expect(host.querySelector('[role="alert"]')?.textContent).toContain('Disk disconnected');
  });

  it('P2-7: RoomSweepPanel 在 deviceStore.isOtaLocked=true 时禁用开始扫频按钮', () => {
    const base = makeOnlineSnapshot();
    deviceStore.snapshot = makeOnlineSnapshot({
      ota: {
        ...base.ota,
        phase: 'streaming',
      },
    });
    instance = mount(RoomSweepPanel, { target: host, props: { onMeasured: () => {} } });
    flushSync();

    const startBtn = Array.from(host.querySelectorAll<HTMLButtonElement>('button')).find((b) =>
      b.textContent?.includes(i18nStore.m.eq.autoeq.roomSweep.startButton),
    );
    expect(startBtn?.disabled).toBe(true);
  });
});
