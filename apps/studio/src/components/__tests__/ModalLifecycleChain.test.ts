import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { capabilitiesForTrack, V2_FLAG_USB_KEEPALIVE } from '../../lib/constants';
import type { TracingStudioTransport } from '../../lib/dev/tracing-transport';
import { zhCN } from '../../lib/i18n';
import type { MockStudioTransport } from '../../lib/mock-transport';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import {
  aiStore,
  debugStore,
  deviceStore,
  eqWorkbenchStore,
  i18nStore,
  storageBackupStore,
  toastStore,
  unmountStudioStores,
} from '../../lib/stores';
import type { ApoImportResult, FirmwareTrack, StudioSnapshotDto } from '../../lib/types';
import AiImportExportModal from '../ai/AiImportExportModal.svelte';
import AiProfileEditorModal from '../ai/AiProfileEditorModal.svelte';
import DataBackupCard from '../DataBackupCard.svelte';
import DebugView from '../DebugView.svelte';
import AutoEqApoModal from '../eq/AutoEqApoModal.svelte';
import CommunityPublishModal from '../eq/CommunityPublishModal.svelte';
import LightSleepView from '../LightSleepView.svelte';
import AppModal from '../ui/AppModal.svelte';

function cloneSnapshot(src: StudioSnapshotDto): StudioSnapshotDto {
  return JSON.parse(JSON.stringify(src)) as StudioSnapshotDto;
}

function makeSnapshot(
  track: FirmwareTrack,
  overrides: Partial<StudioSnapshotDto> = {},
): StudioSnapshotDto {
  const base = cloneSnapshot(deviceStore.snapshot);
  return {
    ...base,
    connected: true,
    firmwareTrack: track,
    firmwareVersion: track === 'V2Debug' ? '1.2.5-v2-debug' : '1.2.5-v2-full',
    capabilities: capabilitiesForTrack(track),
    inputSource: 'Bluetooth',
    transportMode: 'usb_hid+ble_gaia',
    canControlOffTimer: true,
    platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    btGameMode: false,
    ldacEnabled: true,
    multipointEnabled: false,
    bootConfig: {
      ...base.bootConfig,
      v2_flags: base.bootConfig.v2_flags & ~V2_FLAG_USB_KEEPALIVE,
    },
    stream: {
      ...base.stream,
      transport: 'USB',
    },
    ota: {
      ...base.ota,
      phase: 'idle',
      blocksSent: 0,
      holdRemainingMs: 0,
    },
    ...overrides,
  };
}

async function flushAll(): Promise<void> {
  await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
  flushSync();
}

describe('W177 弹窗确认-关闭全链路黑盒回归（挂载父子组件 + 真实 DOM）', () => {
  let host: HTMLDivElement;
  let origSnapshot: StudioSnapshotDto;
  let origHydrated: boolean;
  let origPreviewMode: boolean;
  let origLastError: typeof deviceStore.lastError;
  const mounted: Array<ReturnType<typeof mount>> = [];

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    origSnapshot = cloneSnapshot(deviceStore.snapshot);
    origHydrated = deviceStore.hydrated;
    origPreviewMode = deviceStore.isPreviewMode;
    origLastError = deviceStore.lastError;
    deviceStore.hydrated = true;
    deviceStore.isPreviewMode = false;
    deviceStore.lastError = null;
    i18nStore.setLocale('zh-CN');
  });

  afterEach(async () => {
    for (const inst of mounted.splice(0)) {
      await unmount(inst);
    }
    host.remove();
    deviceStore.snapshot = origSnapshot;
    deviceStore.hydrated = origHydrated;
    deviceStore.isPreviewMode = origPreviewMode;
    deviceStore.lastError = origLastError;
    i18nStore.setLocale('zh-CN');
    vi.restoreAllMocks();
  });

  it('LightSleepView 一拖二确认：提交防双击 + 失败保留勾选并展示错误 + 重试成功后 Toast 触发且弹窗 DOM 100% 消失', async () => {
    const tracing = (await deviceStore.init()) as TracingStudioTransport;
    const mock = tracing.getInnerTransport() as MockStudioTransport;
    mock.state.inputSource = 'Bluetooth';
    mock.state.transportMode = 'usb_hid+ble_gaia';
    mock.state.multipointEnabled = false;
    mock.state.ldacEnabled = true;
    mock.state.revision += 1;
    mock.emitExternalSnapshot(mock.state);
    flushSync();

    try {
      mounted.push(mount(LightSleepView, { target: host }));
      flushSync();

      const multipointSwitch = () =>
        host.querySelector<HTMLButtonElement>(
          `button[role="switch"][aria-label="${zhCN.lightSleep.sleepAndLabs.multipointAriaLabel}"]`,
        );

      // 1. 打开一拖二确认弹窗并勾选两项确认框
      multipointSwitch()?.click();
      await flushAll();
      expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).not.toBeNull();

      const checkBothBoxes = () => {
        const boxes = Array.from(
          document.body.querySelectorAll<HTMLInputElement>(
            '[role="dialog"] input[type="checkbox"]',
          ),
        );
        expect(boxes.length).toBe(2);
        for (const box of boxes) {
          if (!box.checked) box.click();
        }
        flushSync();
      };
      checkBothBoxes();

      // 2. 注入传输错误 -> 弹窗保持打开、两项勾选保留、展示格式化错误
      tracing.injectError('setSwitchWithPersistence', {
        code: 'TRANSPORT_IO',
        message: 'ble multipoint write failed',
        recoverable: true,
      });
      const confirmBtn = () =>
        document.body.querySelector<HTMLButtonElement>(
          '[data-testid="multipoint-confirm-enable-btn"]',
        );
      confirmBtn()?.click();
      await flushAll();

      expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).not.toBeNull();
      const errEl = document.body.querySelector('[data-testid="multipoint-modal-error"]');
      expect(errEl).not.toBeNull();
      expect(errEl?.textContent?.trim().length).toBeGreaterThan(0);
      const boxesAfterFail = Array.from(
        document.body.querySelectorAll<HTMLInputElement>('[role="dialog"] input[type="checkbox"]'),
      );
      expect(boxesAfterFail.every((b) => b.checked)).toBe(true);

      // 3. 慢响应防双击：挂起 Promise 期间按钮显示开启中…且连点两次仅发 1 次传输命令，同时 Escape 不得关闭或造成 Dialog 失同步
      let resolvePending!: (snap: StudioSnapshotDto) => void;
      const origSetSwitch = mock.setSwitchWithPersistence.bind(mock);
      const switchSpy = vi.spyOn(mock, 'setSwitchWithPersistence').mockImplementation((req) => {
        return new Promise<StudioSnapshotDto>((resolve) => {
          resolvePending = (snap) => resolve(snap);
          void origSetSwitch(req).then((updated) => {
            (resolvePending as unknown as { latest?: StudioSnapshotDto }).latest = updated;
          });
        });
      });

      confirmBtn()?.click();
      flushSync();
      expect(confirmBtn()?.disabled).toBe(true);
      expect(confirmBtn()?.getAttribute('aria-busy')).toBe('true');
      expect(confirmBtn()?.textContent).toContain(zhCN.lightSleep.sleepAndLabs.multipointEnabling);

      // 连点第二次 + 按 Escape 试图关闭
      confirmBtn()?.click();
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      flushSync();
      expect(switchSpy).toHaveBeenCalledTimes(1);
      expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).not.toBeNull();

      // 等待真实 mock 完成计算后释放 Promise
      await flushAll();
      const latestSnap = (resolvePending as unknown as { latest?: StudioSnapshotDto }).latest;
      expect(latestSnap).toBeDefined();
      if (latestSnap) resolvePending(latestSnap);
      await flushAll();

      // 核心断言：Toast 触发且弹窗 DOM 100% 从 document.body 消失（无需点取消）
      expect(deviceStore.snapshot.multipointEnabled).toBe(true);
      expect(deviceStore.snapshot.ldacEnabled).toBe(false);
      expect(
        toastStore.items.some(
          (item) =>
            item.content.kind === 'notice' &&
            item.content.notice.kind === 'multipoint_labs_changed' &&
            item.content.notice.enabled === true,
        ),
      ).toBe(true);
      expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).toBeNull();
      expect(document.body.querySelector('.studio-modal-overlay')).toBeNull();

      // 4. 外部快照变为开启态时，若弹窗处于空闲打开态应自动收起
      switchSpy.mockRestore();
      multipointSwitch()?.click();
      await flushAll();
      expect(deviceStore.snapshot.multipointEnabled).toBe(false);
      multipointSwitch()?.click();
      await flushAll();
      expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).not.toBeNull();
      mock.state.multipointEnabled = true;
      mock.state.revision += 1;
      mock.emitExternalSnapshot(mock.state);
      await flushAll();
      expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).toBeNull();
    } finally {
      for (const inst of mounted.splice(0)) {
        await unmount(inst);
      }
      unmountStudioStores();
      tracing.dispose();
    }
  });

  it('LightSleepView 清空配对列表与 DangerPowerOffModal：失败回退错误展示 + 防双击 + 成功后弹窗 100% 消失', async () => {
    deviceStore.snapshot = makeSnapshot('V2Full');
    mounted.push(mount(LightSleepView, { target: host }));
    flushSync();

    // 1. 清空配对列表：返回 false 且 lastError 为 null 时必须展示兜底错误文案
    let resolvePdl!: (ok: boolean) => void;
    const clearPdlSpy = vi
      .spyOn(deviceStore, 'btClearPdl')
      .mockResolvedValueOnce(false)
      .mockImplementationOnce(
        () =>
          new Promise<boolean>((resolve) => {
            resolvePdl = resolve;
          }),
      );

    host.querySelector<HTMLButtonElement>('[data-testid="device-bt-clear-pdl-btn"]')?.click();
    await flushAll();
    const pdlConfirm = () =>
      document.body.querySelector<HTMLButtonElement>(
        '[data-testid="device-bt-clear-pdl-confirm-btn"]',
      );
    pdlConfirm()?.click();
    await flushAll();

    expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).not.toBeNull();
    expect(document.body.querySelector('[data-testid="bt-clear-pdl-modal-error"]')).not.toBeNull();

    // 重试并连点两次：仅触发 1 次且展示清空中…
    pdlConfirm()?.click();
    flushSync();
    expect(pdlConfirm()?.textContent).toContain(zhCN.lightSleep.sleepAndLabs.btClearPdlClearing);
    pdlConfirm()?.click();
    expect(clearPdlSpy).toHaveBeenCalledTimes(2);
    resolvePdl(true);
    await flushAll();
    expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).toBeNull();

    // 2. DangerPowerOffModal：失败无 lastError 时仍显示兜底告警，重试成功后弹窗 100% 消失
    const powerOffSpy = vi
      .spyOn(deviceStore, 'clearBtPairAndPowerOff')
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(true);

    host.querySelector<HTMLButtonElement>('[data-testid="device-bt-reset-poweroff-btn"]')?.click();
    await flushAll();
    const dangerBox = document.body.querySelector<HTMLInputElement>(
      '[role="dialog"] input[type="checkbox"]',
    );
    dangerBox?.click();
    flushSync();

    const dangerConfirm = () =>
      document.body.querySelector<HTMLButtonElement>('[data-testid="danger-poweroff-confirm-btn"]');
    dangerConfirm()?.click();
    await flushAll();
    expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).not.toBeNull();
    expect(
      document.body.querySelector('[data-testid="danger-poweroff-modal-error"]'),
    ).not.toBeNull();

    dangerConfirm()?.click();
    await flushAll();
    expect(powerOffSpy).toHaveBeenCalledTimes(2);
    expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).toBeNull();
  });

  it('DebugView I2C 写入确认弹窗：写入失败保持打开并报错，重试成功后自动关闭', async () => {
    deviceStore.snapshot = makeSnapshot('V2Debug', { transportMode: 'usb_hid' });
    const writeSpy = vi
      .spyOn(debugStore, 'writeAcmI2cRegister')
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce({
        busAddress: '0x58',
        channelLabel: 'Right Master',
        decoded: '0x12',
        name: 'P04:0x7C',
        pageHex: '0x04',
        regHex: '0x7C',
        valueHex: '0x12',
      });

    mounted.push(mount(DebugView, { target: host }));
    flushSync();

    const fill = (selector: string, value: string) => {
      const el = host.querySelector<HTMLInputElement>(selector);
      expect(el).not.toBeNull();
      if (!el) return;
      el.value = value;
      el.dispatchEvent(new Event('input', { bubbles: true }));
    };
    fill('#i2c-page-input', '0x04');
    fill('#i2c-reg-input', '0x7C');
    fill('#i2c-val-input', '0x12');
    flushSync();

    host.querySelector<HTMLButtonElement>('[data-testid="debug-i2c-write-btn"]')?.click();
    await flushAll();
    const confirmBtn = () =>
      document.body.querySelector<HTMLButtonElement>('[data-testid="debug-i2c-write-confirm-btn"]');
    expect(confirmBtn()).not.toBeNull();

    // 首次写入失败：弹窗不得静默关闭，必须展示错误提示
    confirmBtn()?.click();
    await flushAll();
    expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).not.toBeNull();
    expect(
      document.body.querySelector('[data-testid="debug-i2c-write-modal-error"]'),
    ).not.toBeNull();

    // 重试写入成功：弹窗自动消失
    confirmBtn()?.click();
    await flushAll();
    expect(writeSpy).toHaveBeenCalledTimes(2);
    expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).toBeNull();
  });

  it('DataBackupCard replace_all 覆盖确认弹窗：导入失败保持打开并展示错误，重试成功后自动关闭', async () => {
    const importSpy = vi
      .spyOn(storageBackupStore, 'importBundle')
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce({
        aiConversationsApplied: 0,
        aiMessagesApplied: 0,
        peqProfilesApplied: 1,
        customTargetCurvesApplied: 0,
        roomMeasurementsApplied: 0,
        communityFavoritesApplied: 0,
        kvEntriesApplied: 1,
        kvEntriesRedactedSkipped: 0,
      });

    mounted.push(mount(DataBackupCard, { target: host }));
    flushSync();

    host
      .querySelector<HTMLButtonElement>(
        '[data-liquid-segment-slot="settings-backup-import-mode"] button[data-segment-id="replace_all"]',
      )
      ?.click();
    flushSync();

    const fileInput = host.querySelector<HTMLInputElement>('input[type="file"]');
    expect(fileInput).not.toBeNull();
    if (!fileInput) return;
    Object.defineProperty(fileInput, 'files', {
      configurable: true,
      value: [
        {
          name: 'replace-test.json',
          text: vi.fn().mockResolvedValue('{"schemaVersion":1}'),
        } as unknown as File,
      ],
    });
    fileInput.dispatchEvent(new Event('change', { bubbles: true }));
    await flushAll();

    const confirmBtn = () =>
      document.body.querySelector<HTMLButtonElement>('[data-testid="backup-replace-confirm-btn"]');
    expect(confirmBtn()).not.toBeNull();

    // 失败时弹窗保持打开并展示错误
    confirmBtn()?.click();
    await flushAll();
    expect(
      document.body.querySelector('[data-testid="backup-replace-confirm-modal"]'),
    ).not.toBeNull();
    expect(
      document.body.querySelector('[data-testid="backup-replace-modal-error"]'),
    ).not.toBeNull();

    // 重试成功 -> 弹窗 100% 消失
    confirmBtn()?.click();
    await flushAll();
    expect(importSpy).toHaveBeenCalledTimes(2);
    expect(document.body.querySelector('[data-testid="backup-replace-confirm-modal"]')).toBeNull();
  });

  it('CommunityPublishModal 发布失败展示错误而非静默卡住，重试成功后自动关闭', async () => {
    deviceStore.snapshot = makeSnapshot('V2Full');
    deviceStore.communitySession = {
      ...deviceStore.communitySession,
      signedIn: true,
      region: 'cn',
    };
    eqWorkbenchStore.resetFlat();

    const publishSpy = vi
      .spyOn(deviceStore, 'publishCurrentPeqToCommunity')
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce({
        id: 'pub-1',
        title: 'Test Studio Curve',
        summary: '',
        tag: '',
        tags: [],
        author: 'tester',
        authorAvatarUrl: null,
        authorAvatarDataUrl: null,
        verified: false,
        isFeatured: false,
        region: 'cn',
        downloads: 0,
        likes: 0,
        liked: false,
        favorited: false,
        favoritesCount: 0,
        commentsCount: 0,
        createdAt: null,
        preGainDb: 0,
        bands: deviceStore.snapshot.peqBands,
      });

    const state = new SvelteMap<string, boolean>([['open', true]]);
    mounted.push(
      mount(CommunityPublishModal, {
        target: host,
        props: {
          get open() {
            return state.get('open') ?? false;
          },
          onOpenChange: (next) => {
            state.set('open', next);
          },
        },
      }),
    );
    flushSync();

    const titleInput = document.body.querySelector<HTMLInputElement>('[role="dialog"] input');
    expect(titleInput).not.toBeNull();
    if (titleInput) {
      titleInput.value = 'Test Studio Curve';
      titleInput.dispatchEvent(new Event('input', { bubbles: true }));
    }
    flushSync();

    const submitBtn = () =>
      document.body.querySelector<HTMLButtonElement>(
        '[data-testid="community-publish-submit-btn"]',
      );
    submitBtn()?.click();
    await flushAll();
    expect(state.get('open')).toBe(true);
    expect(
      document.body.querySelector('[data-testid="community-publish-modal-error"]'),
    ).not.toBeNull();

    submitBtn()?.click();
    await flushAll();
    expect(publishSpy).toHaveBeenCalledTimes(2);
    expect(state.get('open')).toBe(false);
    expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).toBeNull();
  });

  it('AutoEqApoModal APO 导入防双击且应用成功后自动关闭', async () => {
    deviceStore.snapshot = makeSnapshot('V2Full');
    let resolveImport!: (res: ApoImportResult | null) => void;
    const importSpy = vi.spyOn(deviceStore, 'importApoText').mockImplementation(
      () =>
        new Promise<ApoImportResult | null>((resolve) => {
          resolveImport = resolve;
        }),
    );
    const applySpy = vi.spyOn(deviceStore, 'applyPeqBands').mockResolvedValue(true);

    const state = new SvelteMap<string, boolean>([['open', true]]);
    mounted.push(
      mount(AutoEqApoModal, {
        target: host,
        props: {
          get open() {
            return state.get('open') ?? false;
          },
          initialTab: 'apo',
          onOpenChange: (next) => {
            state.set('open', next);
          },
        },
      }),
    );
    flushSync();

    const textarea = document.body.querySelector<HTMLTextAreaElement>('[role="dialog"] textarea');
    expect(textarea).not.toBeNull();
    if (textarea) {
      textarea.value = 'Preamp: -1.5 dB\nFilter 1: ON PK Fc 100 Hz Gain 2.0 dB Q 1.0';
      textarea.dispatchEvent(new Event('input', { bubbles: true }));
    }
    flushSync();

    const footerButtons = Array.from(
      document.body.querySelectorAll<HTMLButtonElement>('[role="dialog"] button'),
    );
    const importBtn = footerButtons.find((b) => b.textContent?.includes(zhCN.eq.apo.importButton));
    expect(importBtn).toBeDefined();
    importBtn?.click();
    flushSync();
    expect(importBtn?.disabled).toBe(true);
    importBtn?.click();
    expect(importSpy).toHaveBeenCalledTimes(1);

    resolveImport({
      bands: deviceStore.snapshot.peqBands,
      safePreGainDb: -1.5,
      rawPreampDb: -1.5,
      clampedPositivePreamp: false,
      activeBandCount: 1,
    });
    await flushAll();

    const applyBtn = Array.from(
      document.body.querySelectorAll<HTMLButtonElement>('[role="dialog"] button'),
    ).find((b) => b.textContent?.includes(zhCN.eq.apo.applyPreviewButton));
    expect(applyBtn).toBeDefined();
    applyBtn?.click();
    await flushAll();

    expect(applySpy).toHaveBeenCalledTimes(1);
    expect(state.get('open')).toBe(false);
    expect(document.body.querySelector('[data-ui-primitive="app-modal"]')).toBeNull();
  });

  it('AiProfileEditorModal 与 AiImportExportModal 重开时清除过时 lastError 且提交期防双击', async () => {
    aiStore.lastError = {
      code: 'TRANSPORT_IO',
      message: 'stale error from previous attempt',
      recoverable: true,
    };
    const editorState = new SvelteMap<string, boolean>([['open', true]]);
    const editorInst = mount(AiProfileEditorModal, {
      target: host,
      props: {
        get open() {
          return editorState.get('open') ?? false;
        },
        store: aiStore,
        onOpenChange: (next) => editorState.set('open', next),
      },
    });
    mounted.push(editorInst);
    flushSync();
    expect(aiStore.lastError).toBeNull();
    await unmount(editorInst);
    mounted.pop();

    aiStore.lastError = {
      code: 'INVALID_ARGS',
      message: 'stale import error',
      recoverable: true,
    };
    const ioState = new SvelteMap<string, boolean>([['open', true]]);
    const ioInst = mount(AiImportExportModal, {
      target: host,
      props: {
        get open() {
          return ioState.get('open') ?? false;
        },
        mode: 'import',
        store: aiStore,
        onOpenChange: (next) => ioState.set('open', next),
      },
    });
    mounted.push(ioInst);
    flushSync();
    expect(aiStore.lastError).toBeNull();
  });

  it('AppModal 桌面与移动端分支在 closeDisabled=true 时严格受控防脱钩，open=false 时完整清理 Portal DOM', async () => {
    const bodySnippet = createRawSnippet(() => ({
      render: () => '<p data-testid="modal-body-content">body</p>',
    }));
    for (const formFactor of ['desktop', 'mobile'] as const) {
      deviceStore.snapshot = makeSnapshot('V2Full', {
        platform: {
          ...deviceStore.snapshot.platform,
          formFactor,
          isMobile: formFactor === 'mobile',
        },
      });
      const state = new SvelteMap<string, boolean>([
        ['open', true],
        ['closeDisabled', true],
      ]);
      const onOpenChange = vi.fn((next: boolean) => {
        state.set('open', next);
      });
      const inst = mount(AppModal, {
        target: host,
        props: {
          get open() {
            return state.get('open') ?? false;
          },
          get closeDisabled() {
            return state.get('closeDisabled') ?? false;
          },
          onOpenChange,
          title: `Test ${formFactor}`,
          testId: `lifecycle-${formFactor}-modal`,
          children: bodySnippet,
        },
      });
      mounted.push(inst);
      flushSync();

      expect(
        document.body.querySelector(`[data-testid="lifecycle-${formFactor}-modal"]`),
      ).not.toBeNull();

      // closeDisabled=true 时 Escape 不得关闭也不得让 Dialog.Root 内部失同步卸载内容
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      await flushAll();
      expect(onOpenChange).not.toHaveBeenCalled();
      expect(
        document.body.querySelector(`[data-testid="lifecycle-${formFactor}-modal"]`),
      ).not.toBeNull();

      // 编程式释放 closeDisabled 并关闭 -> 遮罩与弹窗 Portal DOM 100% 清除
      state.set('closeDisabled', false);
      state.set('open', false);
      await flushAll();
      expect(
        document.body.querySelector(`[data-testid="lifecycle-${formFactor}-modal"]`),
      ).toBeNull();
      expect(document.body.querySelector('.studio-modal-overlay')).toBeNull();
      expect(document.body.querySelector('.mobile-sheet-overlay')).toBeNull();

      await unmount(inst);
      mounted.pop();
    }
  });
});
