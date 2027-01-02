import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDisconnectedSnapshot, createFlatPeqBands } from '../../lib/constants';
import { MockStudioTransport } from '../../lib/mock-transport';
import { deviceStore, i18nStore, otaStore, quickPeqStore } from '../../lib/stores';
import { QUICK_PEQ_MAX_ITEMS } from '../../lib/stores/quick-peq.svelte';
import type { PeqBand, StudioSnapshotDto } from '../../lib/types';
import QuickPeqManagerModal from '../QuickPeqManagerModal.svelte';

function makeActiveBands(activeCount: number, totalSlots = 8): PeqBand[] {
  return Array.from({ length: totalSlots }, (_, index) => ({
    index,
    freq_hz: 80 + index * 180,
    q: 1.2,
    gain_db: index < activeCount ? (index % 2 === 0 ? -1.5 : 1.0) : 0,
    filter_type: index < activeCount ? 'Peaking' : 'Off',
  }));
}

async function makeOnlineSnapshot(
  track: 'Stock125' | 'V2Lite' | 'V2Full' = 'V2Full',
): Promise<StudioSnapshotDto> {
  const transport = new MockStudioTransport(track, { enableBroadcastChannel: false });
  return transport.getStudioSnapshot();
}

describe('QuickPeqManagerModal 真实挂载行为与防回归测试', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;
  let savedSnapshot: StudioSnapshotDto;
  let savedOtaPhase: typeof otaStore.otaProgress.phase;

  beforeEach(async () => {
    host = document.createElement('div');
    document.body.appendChild(host);
    savedSnapshot = deviceStore.snapshot;
    savedOtaPhase = otaStore.otaProgress.phase;
    deviceStore.snapshot = await makeOnlineSnapshot('V2Full');
    otaStore.otaProgress = { ...otaStore.otaProgress, phase: 'idle' };
    i18nStore.setLocale('zh-CN');
    quickPeqStore.clearAll();
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    deviceStore.snapshot = savedSnapshot;
    otaStore.otaProgress = { ...otaStore.otaProgress, phase: savedOtaPhase };
    quickPeqStore.clearAll();
    vi.restoreAllMocks();
    host.remove();
  });

  it('采用单滚动容器宽弹窗布局，零嵌套 overflow-y-auto 且来源徽章位于元数据行', () => {
    quickPeqStore.add({
      name: '社区精选长名称参考方案用于验证不挤压徽章',
      bands: makeActiveBands(6, 8),
      preGainDb: -1.8,
      sourceKind: 'community',
      sourceId: 'comm-1',
    });

    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open: true,
        initialTab: 'curated',
        onOpenChange: vi.fn(),
        onApplyProfile: vi.fn(),
        onEditInWorkbench: vi.fn(),
      },
    });
    flushSync();

    const modal = document.querySelector<HTMLElement>('[data-testid="quick-peq-manager-modal"]');
    expect(modal).not.toBeNull();
    expect(modal?.className).toContain('max-w-2xl');

    // AppModal 主体是唯一 overflow-y-auto 容器，内部 curated 列表与内容区不得存在嵌套滚动容器
    const scrollContainers = modal?.querySelectorAll('.overflow-y-auto') ?? [];
    expect(scrollContainers).toHaveLength(1);
    const curatedList = modal?.querySelector<HTMLElement>('[data-testid="quick-peq-curated-list"]');
    expect(curatedList).not.toBeNull();
    expect(curatedList?.className).not.toContain('overflow-y-auto');

    // 来源徽章与段数摘要位于同一元数据行，不与标题混排产生孤立徽章折行
    const row = modal?.querySelector<HTMLElement>('[data-testid="quick-peq-saved-row"]');
    const badge = row?.querySelector<HTMLElement>('[data-testid="quick-peq-source-badge"]');
    expect(badge?.textContent?.trim()).toBe('社区');
    expect(badge?.parentElement?.textContent).toContain('6 段 · -1.8 dB');
  });

  it('首项上移与末项下移具备明确禁用态与低透明边界样式，点击排序实时刷新边界', () => {
    quickPeqStore.add({ name: 'Alpha', bands: createFlatPeqBands(), preGainDb: 0 });
    quickPeqStore.add({ name: 'Beta', bands: createFlatPeqBands(), preGainDb: 0 });
    quickPeqStore.add({ name: 'Gamma', bands: createFlatPeqBands(), preGainDb: 0 });

    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open: true,
        onOpenChange: vi.fn(),
        onApplyProfile: vi.fn(),
        onEditInWorkbench: vi.fn(),
      },
    });
    flushSync();

    const getRows = () =>
      Array.from(document.querySelectorAll<HTMLElement>('[data-testid="quick-peq-saved-row"]'));

    let rows = getRows();
    expect(rows).toHaveLength(3);

    const firstUp = rows[0]?.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-move-up-btn"]',
    );
    const firstDown = rows[0]?.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-move-down-btn"]',
    );
    const midUp = rows[1]?.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-move-up-btn"]',
    );
    const midDown = rows[1]?.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-move-down-btn"]',
    );
    const lastUp = rows[2]?.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-move-up-btn"]',
    );
    const lastDown = rows[2]?.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-move-down-btn"]',
    );

    expect(firstUp?.disabled).toBe(true);
    expect(firstUp?.className).toContain('opacity-25');
    expect(firstUp?.className).toContain('pointer-events-none');
    expect(firstDown?.disabled).toBe(false);

    expect(midUp?.disabled).toBe(false);
    expect(midDown?.disabled).toBe(false);

    expect(lastUp?.disabled).toBe(false);
    expect(lastDown?.disabled).toBe(true);
    expect(lastDown?.className).toContain('opacity-25');
    expect(lastDown?.className).toContain('pointer-events-none');

    // 下移首项 Alpha 后，顺序变为 Beta, Alpha, Gamma，新的首项 Beta 上移禁用
    firstDown?.click();
    flushSync();
    rows = getRows();
    expect(quickPeqStore.profiles.map((p) => p.name)).toEqual(['Beta', 'Alpha', 'Gamma']);
    expect(
      rows[0]?.querySelector<HTMLButtonElement>('[data-testid="quick-peq-move-up-btn"]')?.disabled,
    ).toBe(true);
    expect(
      rows[1]?.querySelector<HTMLButtonElement>('[data-testid="quick-peq-move-up-btn"]')?.disabled,
    ).toBe(false);
  });

  it('当前硬件生效的快捷方案高亮展示「已应用」徽章而非重复应用按钮', () => {
    const resA = quickPeqStore.add({
      name: '深夜监听',
      bands: makeActiveBands(4, 8),
      preGainDb: -1.5,
    });
    const resB = quickPeqStore.add({
      name: '清透人声',
      bands: makeActiveBands(5, 8),
      preGainDb: -2.0,
    });
    if (!resA.ok || !resB.ok) throw new Error('expected profiles');

    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      eqPreset: 'CustomPeq',
      peqBands: resA.profile.bands,
      preGainDb: resA.profile.preGainDb,
    };
    quickPeqStore.setActiveProfileId(resA.profile.id);

    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open: true,
        onOpenChange: vi.fn(),
        onApplyProfile: vi.fn(),
        onEditInWorkbench: vi.fn(),
      },
    });
    flushSync();

    const rows = Array.from(
      document.querySelectorAll<HTMLElement>('[data-testid="quick-peq-saved-row"]'),
    );
    expect(rows[0]?.getAttribute('data-active')).toBe('true');
    expect(rows[0]?.querySelector('[data-testid="quick-peq-active-badge"]')?.textContent).toContain(
      '已应用',
    );
    expect(rows[0]?.querySelector('[data-testid="quick-peq-apply-btn"]')).toBeNull();

    expect(rows[1]?.getAttribute('data-active')).toBe('false');
    expect(rows[1]?.querySelector('[data-testid="quick-peq-active-badge"]')).toBeNull();
    expect(
      rows[1]?.querySelector<HTMLButtonElement>('[data-testid="quick-peq-apply-btn"]')?.disabled,
    ).toBe(false);
  });

  it('离线态禁用应用至硬件并保留调音台预览入口，OTA 锁定时同时阻断应用与调音台跳转', () => {
    quickPeqStore.add({ name: '书桌人声', bands: makeActiveBands(4, 8), preGainDb: -1.0 });
    const onApply = vi.fn();
    const onEdit = vi.fn();
    const onOpenChange = vi.fn();

    deviceStore.snapshot = createDisconnectedSnapshot();
    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open: true,
        onOpenChange,
        onApplyProfile: onApply,
        onEditInWorkbench: onEdit,
      },
    });
    flushSync();

    expect(document.querySelector('[data-testid="quick-peq-offline-banner"]')).not.toBeNull();
    const applyBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-apply-btn"]',
    );
    const editBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-workbench-btn"]',
    );
    expect(applyBtn?.disabled).toBe(true);
    expect(editBtn?.disabled).toBe(false);

    applyBtn?.click();
    flushSync();
    expect(onApply).not.toHaveBeenCalled();

    // OTA 锁定时（即便设备在线）应用与调音台编辑按钮全部禁用并展示 OTA 提示横幅
    otaStore.otaProgress = { ...otaStore.otaProgress, phase: 'streaming' };
    flushSync();

    expect(document.querySelector('[data-testid="quick-peq-ota-banner"]')).not.toBeNull();
    expect(applyBtn?.disabled).toBe(true);
    expect(editBtn?.disabled).toBe(true);
    editBtn?.click();
    flushSync();
    expect(onEdit).not.toHaveBeenCalled();
  });

  it('在 8 段固件轨道下识别超 8 段方案并禁直接应用，8 段内方案保持可应用', async () => {
    deviceStore.snapshot = await makeOnlineSnapshot('Stock125');
    quickPeqStore.add({
      name: '12 段扩展方案',
      bands: makeActiveBands(12, 18),
      preGainDb: -2.0,
      maxBands: 18,
    });
    quickPeqStore.add({
      name: '6 段兼容方案',
      bands: makeActiveBands(6, 18),
      preGainDb: -1.0,
      maxBands: 18,
    });

    const onApply = vi.fn();
    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open: true,
        onOpenChange: vi.fn(),
        onApplyProfile: onApply,
        onEditInWorkbench: vi.fn(),
      },
    });
    flushSync();

    const rows = Array.from(
      document.querySelectorAll<HTMLElement>('[data-testid="quick-peq-saved-row"]'),
    );
    expect(rows[0]?.querySelector('[data-testid="quick-peq-band-limit-badge"]')).not.toBeNull();
    const overApplyBtn = rows[0]?.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-apply-btn"]',
    );
    expect(overApplyBtn?.disabled).toBe(true);
    overApplyBtn?.click();
    expect(onApply).not.toHaveBeenCalled();

    expect(rows[1]?.querySelector('[data-testid="quick-peq-band-limit-badge"]')).toBeNull();
    const okApplyBtn = rows[1]?.querySelector<HTMLButtonElement>(
      '[data-testid="quick-peq-apply-btn"]',
    );
    expect(okApplyBtn?.disabled).toBe(false);
  });

  it('重命名支持空白/重名校验、Escape 仅取消编辑不关弹窗、以及提交修剪空白', () => {
    quickPeqStore.add({ name: '监听参考', bands: createFlatPeqBands(), preGainDb: 0 });
    quickPeqStore.add({ name: '人声增强', bands: createFlatPeqBands(), preGainDb: 0 });
    const onOpenChange = vi.fn();

    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open: true,
        onOpenChange,
        onApplyProfile: vi.fn(),
        onEditInWorkbench: vi.fn(),
      },
    });
    flushSync();

    const firstRow = document.querySelector<HTMLElement>('[data-testid="quick-peq-saved-row"]');
    firstRow?.querySelector<HTMLButtonElement>('[data-testid="quick-peq-rename-btn"]')?.click();
    flushSync();

    const input = document.querySelector<HTMLInputElement>(
      '[data-testid="quick-peq-rename-input"]',
    );
    expect(input).not.toBeNull();

    // 空白提交 -> 展示内联错误
    if (input) {
      input.value = '   ';
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }
    flushSync();
    document
      .querySelector<HTMLButtonElement>('[data-testid="quick-peq-rename-confirm-btn"]')
      ?.click();
    flushSync();
    expect(document.querySelector('[data-testid="quick-peq-rename-error"]')?.textContent).toContain(
      '请输入快捷调音名称',
    );

    // 重名提交 -> 展示内联错误
    if (input) {
      input.value = '人声增强';
      input.dispatchEvent(new Event('input', { bubbles: true }));
    }
    flushSync();
    document
      .querySelector<HTMLButtonElement>('[data-testid="quick-peq-rename-confirm-btn"]')
      ?.click();
    flushSync();
    expect(document.querySelector('[data-testid="quick-peq-rename-error"]')?.textContent).toContain(
      '已存在同名配置',
    );

    // Escape 仅取消重命名，不关闭弹窗
    input?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    flushSync();
    expect(document.querySelector('[data-testid="quick-peq-rename-input"]')).toBeNull();
    expect(onOpenChange).not.toHaveBeenCalledWith(false);

    // 重新进入重命名并提交含首尾空格的合法名称 -> 自动 trim 更新
    document
      .querySelector<HTMLElement>('[data-testid="quick-peq-saved-row"]')
      ?.querySelector<HTMLButtonElement>('[data-testid="quick-peq-rename-btn"]')
      ?.click();
    flushSync();
    const input2 = document.querySelector<HTMLInputElement>(
      '[data-testid="quick-peq-rename-input"]',
    );
    if (input2) {
      input2.value = '  书桌近场监听  ';
      input2.dispatchEvent(new Event('input', { bubbles: true }));
    }
    flushSync();
    document
      .querySelector<HTMLButtonElement>('[data-testid="quick-peq-rename-confirm-btn"]')
      ?.click();
    flushSync();
    expect(quickPeqStore.profiles[0]?.name).toBe('书桌近场监听');
  });

  it('删除操作需要两步内联确认，取消或 Escape 安全中止，确认后移除', () => {
    quickPeqStore.add({ name: '待删方案', bands: createFlatPeqBands(), preGainDb: 0 });
    const onOpenChange = vi.fn();

    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open: true,
        onOpenChange,
        onApplyProfile: vi.fn(),
        onEditInWorkbench: vi.fn(),
      },
    });
    flushSync();

    document.querySelector<HTMLButtonElement>('[data-testid="quick-peq-delete-btn"]')?.click();
    flushSync();
    expect(quickPeqStore.count).toBe(1);
    expect(document.querySelector('[data-testid="quick-peq-confirm-delete-btn"]')).not.toBeNull();

    // 点击取消不删除
    document
      .querySelector<HTMLButtonElement>('[data-testid="quick-peq-cancel-delete-btn"]')
      ?.click();
    flushSync();
    expect(quickPeqStore.count).toBe(1);
    expect(document.querySelector('[data-testid="quick-peq-confirm-delete-btn"]')).toBeNull();

    // 再次点击删除 -> 点击确认删除 -> 移除成功
    document.querySelector<HTMLButtonElement>('[data-testid="quick-peq-delete-btn"]')?.click();
    flushSync();
    document
      .querySelector<HTMLButtonElement>('[data-testid="quick-peq-confirm-delete-btn"]')
      ?.click();
    flushSync();
    expect(quickPeqStore.count).toBe(0);
    expect(onOpenChange).not.toHaveBeenCalledWith(false);
  });

  it('达到 12 项上限时禁用新增并展示上限徽章，取消固定已选精选后实时释放配额', () => {
    for (let i = 0; i < QUICK_PEQ_MAX_ITEMS - 1; i++) {
      quickPeqStore.add({ name: `方案 ${i + 1}`, bands: createFlatPeqBands(), preGainDb: 0 });
    }
    quickPeqStore.add({
      name: '桌面极简',
      bands: createFlatPeqBands(),
      preGainDb: 0,
      sourceKind: 'curated',
      sourceId: 'mm3a_desktop_minimal_2b',
    });
    expect(quickPeqStore.count).toBe(QUICK_PEQ_MAX_ITEMS);

    instance = mount(QuickPeqManagerModal, {
      target: host,
      props: {
        open: true,
        initialTab: 'curated',
        onOpenChange: vi.fn(),
        onApplyProfile: vi.fn(),
        onEditInWorkbench: vi.fn(),
      },
    });
    flushSync();

    expect(document.querySelector('[data-testid="quick-peq-capacity-full-badge"]')).not.toBeNull();

    const curatedButtons = Array.from(
      document.querySelectorAll<HTMLButtonElement>('[data-testid="quick-peq-curated-toggle-btn"]'),
    );
    // 第 1 项已固定（可点击取消固定），第 2 项未固定（满额禁用）
    expect(curatedButtons[0]?.disabled).toBe(false);
    expect(curatedButtons[1]?.disabled).toBe(true);

    // 取消固定第 1 项 -> 配额释放至 11/12，未固定项实时恢复可用
    curatedButtons[0]?.click();
    flushSync();
    expect(quickPeqStore.count).toBe(QUICK_PEQ_MAX_ITEMS - 1);
    expect(document.querySelector('[data-testid="quick-peq-capacity-full-badge"]')).toBeNull();
    expect(curatedButtons[1]?.disabled).toBe(false);
  });
});
